// The add-downloads dialog: a fixed one-line input on top, the list (the only part that
// scrolls), and fixed options at the bottom. Links arrive from the clipboard, the browser
// extension, an imported or dropped text file, links dragged in, or pasted here (several at
// once). Each row shows which module will resolve it and its categories (filled in from the
// rules; changing them makes them the user's choice). A link whose module lists several files
// (a shared folder) turns into one row per file under a header, to pick which to add.
import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  Box,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  IconButton,
  ListItemText,
  MenuItem,
  Radio,
  RadioGroup,
  Select,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import RemoveIcon from '@mui/icons-material/Close';
import BrowserIcon from '@mui/icons-material/Cookie';
import UploadIcon from '@mui/icons-material/Upload';
import FolderIcon from '@mui/icons-material/FolderOpen';
import ExpandIcon from '@mui/icons-material/ExpandMore';
import CollapsedIcon from '@mui/icons-material/ChevronRight';
import { useTranslation } from 'react-i18next';
import { chooseLinkList } from './ImportListButton';
import { categoryFolder } from '../utils/categories';
import { backend, type AddItem, type InstalledInfo, type StartMode } from '../backend';
import { useCategories } from '../hooks/useCategories';
import { useDownloadPath } from '../hooks/useDownloadPath';
import { invoke } from '../utils/tauri';
import { keepExtension } from '../utils/filename';
import { linksDropped, linksIn } from '../utils/links';
import { formatBytes } from '../utils/downloadCalculations';
import { pathProblem } from '../utils/paths';
import HeaderFieldsEditor from './HeaderFieldsEditor';
import { emptyHeaderFields, fromHeaderFields, type HeaderFields, type HeaderPairs } from '../utils/headers';

interface Row {
  key: number;
  url: string;
  /** From the browser extension; the "Headers" option adds to them. */
  headers: HeaderPairs;
  /** The page the browser extension found the link on. */
  pageUrl: string | null;
  /** Shown in the name field: the link's own name, or what the user typed. */
  filename: string;
  /** The user typed the name: it is kept even if the server or module names the file. */
  filenameEdited: boolean;
  /** The file's own name, when known: a typed name without an extension takes its extension. */
  original: string | null;
  module: InstalledInfo | null;
  tags: string[];
  /** The user changed the categories: they are sent as the user's choice. */
  tagsEdited: boolean;
  error: string | null;
  /** Its module is reading what the link holds. */
  listing: boolean;
  /** For a file of a shared folder: its group's key, folder inside the share, size, and
   * whether to add it. */
  group?: number;
  folder: string | null;
  size: number | null;
  selected: boolean;
  /** What the user answered its module while it listed the link (an extraction code). */
  answers: Record<string, string>;
  /** From an imported list; the note for all is used when it has none. */
  note: string | null;
  /** The share's extraction code, written next to the link. */
  code: string | null;
}

/** A shared folder whose files are rows of their own. */
interface Group {
  key: number;
  url: string;
  collapsed: boolean;
}

const chosen = (r: Row) => r.group === undefined || r.selected;

type Start = 'now' | 'paused' | 'at';

let nextKey = 1;

/** Row headers first; an option header of the same name replaces it. */
function mergeHeaders(own: HeaderPairs, extra: HeaderPairs): HeaderPairs {
  const names = new Set(extra.map(([n]) => n.toLowerCase()));
  return [...own.filter(([n]) => !names.has(n.toLowerCase())), ...extra];
}

const hostOf = (url: string) => {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
};

/** `initial`: links that were waiting when the dialog opened; `onClose` drops the list. */
const AddDownloads: React.FC<{ initial: AddItem[]; onClose: () => void }> = ({ initial, onClose }) => {
  const { t } = useTranslation();
  const { categories } = useCategories();
  // Typed or picked; only for this batch. A missing folder is created when downloading.
  const { path, setPath, openDirectoryPicker } = useDownloadPath();
  const problem = pathProblem(path);
  const [rows, setRows] = useState<Row[]>([]);
  const [groups, setGroups] = useState<Group[]>([]);
  const [keepFolders, setKeepFolders] = useState(true);
  const [input, setInput] = useState('');
  const [start, setStart] = useState<Start>('now');
  const [scheduleAt, setScheduleAt] = useState('');
  const [headers, setHeaders] = useState<HeaderFields>(emptyHeaderFields);
  const [editingHeaders, setEditingHeaders] = useState(false);
  /** Given to every download added. */
  const [note, setNote] = useState('');
  const [dragging, setDragging] = useState(false);
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  /** Everything submitted was added: close once the list is empty. */
  const [done, setDone] = useState(false);
  const rowsRef = useRef(rows);
  rowsRef.current = rows;
  const groupsRef = useRef(groups);
  groupsRef.current = groups;

  const update = (key: number, patch: Partial<Row>) => setRows((all) => all.map((r) => (r.key === key ? { ...r, ...patch } : r)));

  /** A link its module lists as several files becomes a group with a row per file; a single
   * file takes the module's link, name and answers (an extraction code the user typed). */
  const expand = useCallback(async (key: number, url: string, code: string | null) => {
    update(key, { listing: true });
    let files;
    try {
      files = await backend.urls.list(url, code);
    } catch (e) {
      update(key, { listing: false, error: e instanceof Error ? e.message : String(e) });
      return;
    }
    if (files.length <= 1) {
      const [file] = files;
      setRows((all) =>
        all.map((r) => {
          if (r.key !== key) return r;
          if (!file) return { ...r, listing: false };
          const filename = r.filenameEdited ? r.filename : (file.filename ?? r.filename);
          return { ...r, listing: false, url: file.url, filename, original: file.filename ?? r.original, size: file.size, answers: file.answers };
        }),
      );
      return;
    }
    const tags = await Promise.all(files.map((f) => backend.categories.match(f.url, f.filename).catch(() => [] as string[])));
    setGroups((all) => [...all, { key, url, collapsed: false }]);
    setRows((all) =>
      all.flatMap((r) =>
        r.key !== key
          ? [r]
          : files.map((f, i) => ({
              ...r,
              key: nextKey++,
              url: f.url,
              filename: f.filename ?? '',
              filenameEdited: false,
              original: f.filename,
              tags: r.tagsEdited ? r.tags : tags[i],
              listing: false,
              group: key,
              folder: f.folder,
              size: f.size,
              selected: true,
              answers: f.answers,
            })),
      ),
    );
  }, []);

  /** Module, the link's own name, and the categories the rules give it. */
  const inspect = useCallback(async ({ key, url, code, ...row }: Row) => {
    const filename = row.filenameEdited ? row.filename : null;
    const info = await backend.urls.inspect(url).catch(() => null);
    const name = filename ?? (info?.module ? null : (info?.filename ?? null));
    const tags = await backend.categories.match(url, name).catch(() => [] as string[]);
    setRows((all) =>
      all.map((r) =>
        r.key !== key
          ? r
          : {
              ...r,
              module: info?.module ?? null,
              filename: r.filenameEdited ? r.filename : (name ?? ''),
              original: r.original ?? (!info?.module && info?.downloadable ? info.filename : null),
              tags: r.tagsEdited ? r.tags : tags,
            },
      ),
    );
    if (info?.module) await expand(key, url, code);
  }, [expand]);

  /** The typed name is final: give it its extension and the categories the rules give it. */
  const named = async (row: Row) => {
    if (!row.filenameEdited) return;
    const filename = keepExtension(row.filename.trim(), row.filename.trim() ? row.original : null);
    update(row.key, { filename });
    if (row.tagsEdited) return;
    const tags = await backend.categories.match(row.url, filename || row.original).catch(() => null);
    if (tags) setRows((all) => all.map((r) => (r.key === row.key && !r.tagsEdited ? { ...r, tags } : r)));
  };

  const addItems = useCallback(
    (items: AddItem[]) => {
      const known = new Set([...rowsRef.current.map((r) => r.url), ...groupsRef.current.map((g) => g.url)]);
      const added: Row[] = [];
      for (const i of items) {
        if (known.has(i.url)) continue;
        known.add(i.url);
        added.push({
          key: nextKey++,
          url: i.url,
          headers: i.headers,
          pageUrl: i.pageUrl ?? null,
          filename: i.filename ?? '',
          filenameEdited: !!i.filename,
          original: i.filename ?? null,
          module: null,
          tags: i.tags ?? [],
          tagsEdited: !!i.tags,
          error: null,
          listing: false,
          folder: i.folder ?? null,
          size: null,
          selected: true,
          answers: {},
          note: i.note ?? null,
          code: i.code ?? null,
        });
      }
      setRows((all) => [...all, ...added]);
      added.forEach((r) => inspect(r));
    },
    [inspect],
  );
  // Links waiting in the backend: now, and whenever more arrive while the dialog is open.
  useEffect(() => {
    const take = () => backend.addWindow.take().then(addItems).catch(() => {});
    let stop: (() => void) | undefined;
    let disposed = false;
    backend.events.onAddItemsReady(take).then((u) => (disposed ? u() : (stop = u)));
    addItems(initial);
    backend.addWindow
      .take()
      .then(async (taken) => {
        addItems(taken);
        // Opened with nothing to add: offer the link on the clipboard, if it is one.
        if (initial.length + taken.length > 0) return;
        const content = (await invoke<string>('get_clipboard_content').catch(() => '')).trim();
        // One line: the field would drop the line breaks and join what they separate.
        if (!disposed && linksIn(content).length === 1) setInput((v) => v || content.replace(/\s+/g, ' '));
      })
      .catch(() => {});
    return () => {
      disposed = true;
      stop?.();
    };
    // `initial` is read once, when the dialog opens.
  }, [addItems]);

  const addInput = () => {
    addItems(linksIn(input));
    setInput('');
  };

  const importFile = async () => {
    const file = await chooseLinkList(t('addWindow.linkLists'));
    // The backend reads the file and hands the links back through `take`.
    if (file) await backend.addWindow.import(file).catch((e) => setMessage(e.message));
  };

  // Links dragged from a browser, or text files from Explorer.
  const onDrop = async (e: React.DragEvent) => {
    e.preventDefault();
    setDragging(false);
    addItems(await linksDropped(e.dataTransfer));
  };

  const submit = async () => {
    setAdding(true);
    setMessage(null);
    const how: StartMode =
      start === 'at' && scheduleAt ? { mode: 'at', at: new Date(scheduleAt).toISOString() } : start === 'paused' ? { mode: 'later' } : { mode: 'now' };
    const extra = fromHeaderFields(headers);
    let failed = 0;
    const submitted = rowsRef.current;
    for (const row of submitted.filter(chosen)) {
      try {
        await backend.downloads.add({
          url: row.url,
          // A name the user left alone may still be replaced by the server's or the module's.
          filename: row.filenameEdited ? row.filename.trim() || null : null,
          dir: path.trim(),
          start: how,
          headers: mergeHeaders(row.headers, extra),
          tags: row.tagsEdited ? row.tags : null,
          folder: keepFolders ? row.folder : null,
          answers: row.answers,
          note: row.note || note,
          pageUrl: row.pageUrl,
        });
        setRows((all) => all.filter((r) => r.key !== row.key));
      } catch (e) {
        failed++;
        update(row.key, { error: e instanceof Error ? e.message : String(e) });
      }
    }
    // Files left unticked go with their group.
    const skipped = new Set(submitted.filter((r) => !chosen(r)).map((r) => r.key));
    setRows((all) => all.filter((r) => !skipped.has(r.key)));
    setAdding(false);
    setDone(failed === 0);
  };

  useEffect(() => {
    setGroups((all) => (all.some((g) => !rows.some((r) => r.group === g.key)) ? all.filter((g) => rows.some((r) => r.group === g.key)) : all));
  }, [rows]);

  const setGroup = (key: number, patch: Partial<Row>) => setRows((all) => all.map((r) => (r.group === key ? { ...r, ...patch } : r)));
  const toggleGroup = (key: number) => setGroups((all) => all.map((g) => (g.key === key ? { ...g, collapsed: !g.collapsed } : g)));
  const close = onClose;
  // Links that arrived while adding keep the dialog open.
  useEffect(() => {
    if (done && rows.length === 0) close();
    else if (done) setDone(false);
  }, [done, rows.length]);
  /** Above a shared folder's files: collapse, tick all, how many and how big, remove all. */
  const groupHeader = (group: Group, module: InstalledInfo | null) => {
    const files = rows.filter((r) => r.group === group.key);
    const picked = files.filter((r) => r.selected);
    return (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5, px: 0.5, py: 0.25, borderBottom: 1, borderColor: 'divider', bgcolor: 'action.hover' }}>
        <IconButton aria-expanded={!group.collapsed} aria-label={hostOf(group.url)} onClick={() => toggleGroup(group.key)}>
          {group.collapsed ? <CollapsedIcon fontSize="small" /> : <ExpandIcon fontSize="small" />}
        </IconButton>
        <Tooltip title={t('addWindow.selectFiles')}>
          <Checkbox
            sx={{ p: 0.5 }}
            checked={picked.length === files.length}
            indeterminate={picked.length > 0 && picked.length < files.length}
            onChange={(e) => setGroup(group.key, { selected: e.target.checked })}
          />
        </Tooltip>
        <Typography variant="body2" noWrap title={group.url} sx={{ flex: 1, minWidth: 0 }}>
          {hostOf(group.url)} · {module?.name}
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {t('addWindow.shareFiles', { count: picked.length, size: formatBytes(picked.reduce((n, r) => n + (r.size ?? 0), 0)) })}
        </Typography>
        <Tooltip title={t('addWindow.remove')}>
          <IconButton onClick={() => setRows((all) => all.filter((r) => r.group !== group.key))}>
            <RemoveIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Box>
    );
  };

  const customHeaders = fromHeaderFields(headers).length;
  const toAdd = rows.filter(chosen).length;
  const anyFolders = rows.some((r) => r.folder);
  const fixed = { flexShrink: 0, bgcolor: 'background.paper', borderColor: 'divider' };

  return (
    <Box
      sx={{ display: 'flex', flexDirection: 'column', height: '100%' }}
      onDragOver={(e) => {
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={(e) => e.currentTarget === e.target && setDragging(false)}
      onDrop={onDrop}
    >
      {/* Input: one line; pasting several links adds them all to the list. */}
      <Box sx={{ borderBottom: 1, ...fixed, display: 'flex', gap: 0.75, p: 1, alignItems: 'center' }}>
        <TextField
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && linksIn(input).length > 0 && addInput()}
          onPaste={(e) => {
            const text = e.clipboardData.getData('text');
            const links = linksIn(text);
            // A link alone can still be edited; several, or one inside other text, go straight in.
            if (links.length > 1 || (links.length === 1 && links[0].url !== text.trim())) {
              e.preventDefault();
              addItems(links);
            }
          }}
          placeholder={t('addWindow.pastePlaceholder')}
          fullWidth
          autoFocus
          slotProps={{ htmlInput: { spellCheck: false, 'aria-label': t('addWindow.pastePlaceholder') } }}
        />
        <Button variant="outlined" onClick={addInput} disabled={linksIn(input).length === 0}>
          {t('addWindow.add')}
        </Button>
        <Button color="inherit" startIcon={<UploadIcon fontSize="small" />} onClick={importFile}>
          {t('addWindow.importList')}
        </Button>
      </Box>

      {/* The list: the only part that scrolls. */}
      <Box sx={{ flex: 1, overflow: 'auto', position: 'relative', outline: dragging ? 2 : 0, outlineColor: 'primary.main', outlineOffset: -2 }}>
        {rows.length === 0 ? (
          <Typography variant="body2" color="text.secondary" sx={{ p: 4, textAlign: 'center' }}>
            {t('addWindow.empty')}
          </Typography>
        ) : (
          rows.map((row, i) => {
            const group = row.group === undefined ? undefined : groups.find((g) => g.key === row.group);
            return (
              <React.Fragment key={row.key}>
                {group && rows[i - 1]?.group !== group.key && groupHeader(group, row.module)}
                {!group?.collapsed && (
                  <Box
                    sx={{
                      display: 'grid',
                      gridTemplateColumns: 'minmax(0, 1fr) 180px 28px',
                      gap: 1,
                      alignItems: 'center',
                      px: 1,
                      py: 0.75,
                      borderBottom: 1,
                      borderColor: 'divider',
                      '&:hover .remove, .remove:focus-visible': { opacity: 1 },
                    }}
                  >
                    <Box sx={{ minWidth: 0, display: 'flex', alignItems: 'flex-start', gap: 0.5, pl: group ? 3 : 0 }}>
                      {group && (
                        <Checkbox
                          sx={{ p: 0.5 }}
                          checked={row.selected}
                          onChange={(e) => update(row.key, { selected: e.target.checked })}
                          slotProps={{ input: { 'aria-label': row.filename || row.url } }}
                        />
                      )}
                      <Box sx={{ minWidth: 0, flex: 1 }}>
                        <TextField
                          value={row.filename}
                          placeholder={row.module ? t('addWindow.namedBySite') : ''}
                          onChange={(e) => update(row.key, { filename: e.target.value, filenameEdited: true })}
                          onBlur={() => named(row)}
                          fullWidth
                          variant="standard"
                          slotProps={{ htmlInput: { spellCheck: false, 'aria-label': t('downloads.details.filename') } }}
                        />
                        <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5, mt: 0.25, minWidth: 0 }}>
                          {row.headers.length > 0 && (
                            <Tooltip title={`${t('addWindow.browserHeaders')}: ${row.headers.map(([n]) => n).join(', ')}`}>
                              <BrowserIcon sx={{ fontSize: 13, color: 'text.secondary' }} />
                            </Tooltip>
                          )}
                          <Typography
                            variant="caption"
                            noWrap
                            color={row.error ? 'error' : 'text.secondary'}
                            title={row.error ?? row.url}
                            sx={{ minWidth: 0 }}
                          >
                            {row.error ??
                              (group
                                ? [row.folder, row.size === null ? null : formatBytes(row.size)].filter(Boolean).join(' · ')
                                : row.listing
                                  ? t('addWindow.readingShare')
                                  : [
                                      hostOf(row.url),
                                      row.module ? t('modules.match.resolvedBy', { name: row.module.name }) : t('downloads.details.directDownload'),
                                      // From an imported list.
                                      row.folder,
                                    ]
                                      .filter(Boolean)
                                      .join(' · '))}
                          </Typography>
                        </Box>
                      </Box>
                    </Box>
                    <Select
                      multiple
                      fullWidth
                      variant="standard"
                      value={row.tags}
                      displayEmpty
                      inputProps={{ 'aria-label': t('downloads.menu.categories') }}
                      disabled={categories.length === 0}
                      onChange={(e) => update(row.key, { tags: typeof e.target.value === 'string' ? [] : e.target.value, tagsEdited: true })}
                      renderValue={(tags) =>
                        tags.length === 0 ? (
                          <Typography variant="body2" color="text.disabled" component="span">
                            {categories.length === 0 ? t('categories.none') : t('addWindow.noCategory')}
                          </Typography>
                        ) : (
                          [categories.filter((c) => tags.includes(c.id)).map((c) => c.name).join(', '), categoryFolder(categories, tags)]
                            .filter(Boolean)
                            .join(' → ')
                        )
                      }
                    >
                      {categories.map((c) => (
                        <MenuItem key={c.id} value={c.id} sx={{ py: 0 }}>
                          <Checkbox checked={row.tags.includes(c.id)} tabIndex={-1} sx={{ p: 0.5, mr: 0.5 }} slotProps={{ input: { 'aria-hidden': true } }} />
                          <ListItemText primary={c.name} />
                        </MenuItem>
                      ))}
                    </Select>
                    <Tooltip title={t('addWindow.remove')}>
                      <IconButton className="remove" sx={{ opacity: 0 }} onClick={() => setRows((all) => all.filter((r) => r.key !== row.key))}>
                        <RemoveIcon fontSize="small" />
                      </IconButton>
                    </Tooltip>
                  </Box>
                )}
              </React.Fragment>
            );
          })
        )}
      </Box>

      {/* Options for every row: fixed at the bottom. */}
      <Box sx={{ borderTop: 1, ...fixed, p: 1, display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.5, rowGap: 0.75, alignItems: 'center' }}>
        <Typography variant="body2" color="text.secondary">
          {t('addWindow.saveTo')}
        </Typography>
        <Box sx={{ display: 'flex', gap: 0.75, alignItems: 'flex-start' }}>
          <TextField
            value={path}
            fullWidth
            onChange={(e) => setPath(e.target.value)}
            error={!!problem}
            helperText={problem && t(`addWindow.pathProblem.${problem}`)}
            slotProps={{ htmlInput: { spellCheck: false, 'aria-label': t('addWindow.saveTo') } }}
          />
          <Button color="inherit" startIcon={<FolderIcon fontSize="small" />} onClick={openDirectoryPicker}>
            {t('common.browse')}
          </Button>
          {anyFolders && (
            <FormControlLabel
              sx={{ ml: 0.5, whiteSpace: 'nowrap' }}
              control={<Checkbox checked={keepFolders} onChange={(e) => setKeepFolders(e.target.checked)} />}
              label={t('addWindow.keepFolders')}
            />
          )}
        </Box>

        <Typography variant="body2" color="text.secondary">
          {t('addWindow.start')}
        </Typography>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
          <RadioGroup row aria-label={t('addWindow.start')} value={start} onChange={(e) => setStart(e.target.value as Start)}>
            <FormControlLabel value="now" control={<Radio />} label={t('addWindow.startNow')} />
            <FormControlLabel value="paused" control={<Radio />} label={t('addWindow.startPaused')} />
            <FormControlLabel value="at" control={<Radio />} label={t('addWindow.startAt')} />
          </RadioGroup>
          <TextField
            type="datetime-local"
            value={scheduleAt}
            disabled={start !== 'at'}
            onChange={(e) => setScheduleAt(e.target.value)}
            sx={{ width: 220 }}
            slotProps={{ htmlInput: { 'aria-label': t('addWindow.startAt') } }}
          />
          <Box sx={{ flex: 1 }} />
          <Button color="inherit" onClick={() => setEditingHeaders(true)}>
            {customHeaders ? t('addWindow.headersCount', { count: customHeaders }) : t('addWindow.headers')}
          </Button>
        </Box>

        <Typography variant="body2" color="text.secondary">
          {t('downloads.details.note')}
        </Typography>
        <TextField value={note} onChange={(e) => setNote(e.target.value)} placeholder={t('addWindow.notePlaceholder')} fullWidth slotProps={{ htmlInput: { 'aria-label': t('downloads.details.note') } }} />

        {/* An error takes the count's place, so the list above does not move. */}
        <Box sx={{ gridColumn: '1 / -1', display: 'flex', alignItems: 'center', gap: 1, pt: 0.5 }}>
          <Typography variant="body2" color={message ? 'error' : 'text.secondary'} role={message ? 'alert' : undefined} sx={{ flex: 1, minWidth: 0 }}>
            {message ?? t('addWindow.count', { count: toAdd })}
          </Typography>
          <Button color="inherit" onClick={close}>
            {t('common.cancel')}
          </Button>
          <Button variant="contained" onClick={submit} disabled={adding || toAdd === 0 || !!problem || rows.some((r) => r.listing) || (start === 'at' && !scheduleAt)}>
            {t('addWindow.addAll')}
          </Button>
        </Box>
      </Box>

      <Dialog open={editingHeaders} onClose={() => setEditingHeaders(false)} maxWidth="sm" fullWidth>
        <DialogTitle>{t('addWindow.headersTitle')}</DialogTitle>
        <DialogContent>
          <HeaderFieldsEditor value={headers} onChange={setHeaders} />
        </DialogContent>
        <DialogActions>
          <Button variant="contained" onClick={() => setEditingHeaders(false)}>
            {t('common.close')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
};

/**
 * The dialog around `AddDownloads`. It opens when links arrive (clipboard, browser extension,
 * an imported list) or the user asks for it, and its list lives only while it is open.
 */
const AddDownloadsDialog: React.FC = () => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [initial, setInitial] = useState<AddItem[]>([]);

  useEffect(() => {
    // Links that came before this page loaded (the app was started for them).
    backend.addWindow
      .take()
      .then((items) => {
        if (items.length === 0) return;
        setInitial(items);
        setOpen(true);
      })
      .catch(() => {});
    let stop: (() => void) | undefined;
    let disposed = false;
    // An open dialog takes the links itself; a closed one opens and takes them when it mounts.
    backend.events.onAddItemsReady(() => setOpen(true)).then((u) => (disposed ? u() : (stop = u)));
    return () => {
      disposed = true;
      stop?.();
    };
  }, []);

  const close = useCallback(() => {
    setOpen(false);
    setInitial([]);
  }, []);

  return (
    <Dialog
      open={open}
      // A stray click beside it must not drop the list.
      onClose={(_, reason) => reason !== 'backdropClick' && close()}
      maxWidth="md"
      fullWidth
      slotProps={{ paper: { 'aria-label': t('downloads.addDownload'), sx: { height: 'min(600px, calc(100% - 64px))' } } }}
    >
      {open && <AddDownloads initial={initial} onClose={close} />}
    </Dialog>
  );
};

export default AddDownloadsDialog;
