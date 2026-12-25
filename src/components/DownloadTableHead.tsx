// The download table's header: click a column to sort by it, drag it to move it, drag its edge
// to resize it, right-click to choose which columns show.
import React, { useEffect, useRef, useState } from 'react';
import { Box, Checkbox, Divider, ListItemIcon, ListItemText, Menu, MenuItem, TableCell, TableHead, TableRow, TableSortLabel } from '@mui/material';
import { useAtom, useAtomValue } from 'jotai';
import { useTranslation } from 'react-i18next';
import { SortableContext, horizontalListSortingStrategy, useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import {
  COLUMNS,
  DEFAULT_LAYOUT,
  MIN_COLUMN_WIDTH,
  columnLayoutAtom,
  moveColumn,
  nextSort,
  visibleColumnsAtom,
  type ColumnKey,
} from '../stores/columnsStore';

const LABEL: Record<ColumnKey, string> = {
  filename: 'downloads.details.filename',
  fileSize: 'downloads.details.fileSize',
  progress: 'common.progress',
  currentSpeed: 'downloads.statistics.currentSpeed',
  status: 'downloads.status.title',
  actions: 'downloads.actions.title',
  createdAt: 'downloads.details.createdAt',
  timeRemaining: 'downloads.statistics.timeRemaining',
};
const ALIGN: Partial<Record<ColumnKey, 'right' | 'center'>> = { fileSize: 'right', currentSpeed: 'right', actions: 'center', timeRemaining: 'right' };

/** Ids of the header's draggable cells, told apart from the rows' (task ids). */
const PREFIX = 'column:';
export const columnId = (key: ColumnKey) => `${PREFIX}${key}`;
export const columnOf = (id: string | number): ColumnKey | null =>
  String(id).startsWith(PREFIX) ? (String(id).slice(PREFIX.length) as ColumnKey) : null;

const HeaderCell: React.FC<{ column: ColumnKey; onMenu: (column: ColumnKey, x: number, y: number) => void }> = ({ column, onMenu }) => {
  const { t } = useTranslation();
  const [{ widths, sort }, setLayout] = useAtom(columnLayoutAtom);
  const { listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: columnId(column) });
  const [resizing, setResizing] = useState(false);
  const from = useRef({ x: 0, width: 0 });
  const width = widths[column];
  const active = sort?.key === column;

  useEffect(() => {
    if (!resizing) return;
    const onMove = (e: MouseEvent) =>
      setLayout({ widths: { ...widths, [column]: Math.max(MIN_COLUMN_WIDTH, from.current.width + e.clientX - from.current.x) } });
    const onUp = () => setResizing(false);
    document.addEventListener('mousemove', onMove);
    document.addEventListener('mouseup', onUp);
    return () => {
      document.removeEventListener('mousemove', onMove);
      document.removeEventListener('mouseup', onUp);
    };
  }, [resizing, column, widths, setLayout]);

  return (
    <TableCell
      ref={setNodeRef}
      {...listeners}
      align={ALIGN[column] ?? 'left'}
      aria-sort={active ? (sort.direction === 'asc' ? 'ascending' : 'descending') : undefined}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(column, e.clientX, e.clientY);
      }}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      sx={{ width, minWidth: width, maxWidth: width, whiteSpace: 'nowrap', overflow: 'hidden', opacity: isDragging ? 0.8 : undefined, zIndex: isDragging ? 3 : undefined }}
    >
      {column === 'actions' ? (
        t(LABEL[column])
      ) : (
        <TableSortLabel active={active} direction={active ? sort.direction : 'asc'} onClick={() => setLayout({ sort: nextSort(sort, column) })}>
          {t(LABEL[column])}
        </TableSortLabel>
      )}
      <Box
        // Not a drag of the column, nor a click on it.
        onPointerDown={(e) => e.stopPropagation()}
        onMouseDown={(e) => {
          e.preventDefault();
          from.current = { x: e.clientX, width };
          setResizing(true);
        }}
        sx={{
          position: 'absolute',
          right: 0,
          top: 0,
          bottom: 0,
          width: 5,
          cursor: 'col-resize',
          borderRight: 1,
          borderColor: resizing ? 'primary.main' : 'divider',
          '&:hover': { borderColor: 'primary.main' },
        }}
      />
    </TableCell>
  );
};

const DownloadTableHead: React.FC = () => {
  const { t } = useTranslation();
  const columns = useAtomValue(visibleColumnsAtom);
  const [{ order, hidden }, setLayout] = useAtom(columnLayoutAtom);
  const [menu, setMenu] = useState<{ column: ColumnKey; x: number; y: number } | null>(null);
  const close = () => setMenu(null);
  const at = menu ? columns.indexOf(menu.column) : -1;
  const moveTo = (target: ColumnKey) => {
    setLayout({ order: moveColumn(order, menu!.column, target) });
    close();
  };

  return (
    <TableHead>
      <TableRow>
        <SortableContext items={columns.map(columnId)} strategy={horizontalListSortingStrategy}>
          {columns.map((column) => (
            <HeaderCell key={column} column={column} onMenu={(c, x, y) => setMenu({ column: c, x, y })} />
          ))}
        </SortableContext>
      </TableRow>
      <Menu open={menu !== null} onClose={close} anchorReference="anchorPosition" anchorPosition={menu ? { top: menu.y, left: menu.x } : undefined}>
        {/* The name says which download a row is: it always shows. */}
        {COLUMNS.filter((column) => column !== 'filename').map((column) => {
          const shown = !hidden.includes(column);
          return (
            <MenuItem
              key={column}
              role="menuitemcheckbox"
              aria-checked={shown}
              onClick={() => setLayout({ hidden: shown ? [...hidden, column] : hidden.filter((k) => k !== column) })}
              sx={{ py: 0 }}
            >
              <ListItemIcon>
                <Checkbox edge="start" checked={shown} tabIndex={-1} sx={{ p: 0.5 }} slotProps={{ input: { 'aria-hidden': true } }} />
              </ListItemIcon>
              <ListItemText>{t(LABEL[column])}</ListItemText>
            </MenuItem>
          );
        })}
        <Divider />
        <MenuItem disabled={at <= 0} onClick={() => moveTo(columns[at - 1])}>
          {t('downloads.columns.moveLeft')}
        </MenuItem>
        <MenuItem disabled={at < 0 || at === columns.length - 1} onClick={() => moveTo(columns[at + 1])}>
          {t('downloads.columns.moveRight')}
        </MenuItem>
        <MenuItem
          onClick={() => {
            setLayout(DEFAULT_LAYOUT);
            close();
          }}
        >
          {t('downloads.columns.reset')}
        </MenuItem>
      </Menu>
    </TableHead>
  );
};

export default DownloadTableHead;
