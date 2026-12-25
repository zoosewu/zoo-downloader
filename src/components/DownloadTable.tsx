// The download table: a row per download, in queue order (drag to change it) or sorted by a column.
import React, { useState, useRef, useEffect, useCallback, useMemo } from 'react';
import {
  Table,
  TableBody,
  TableContainer,
  Box,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { DndContext, PointerSensor, closestCenter, useSensor, useSensors, type CollisionDetection, type DragEndEvent } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { useAtom, useAtomValue, useSetAtom, useStore } from 'jotai';
import DownloadTableHead, { columnOf } from './DownloadTableHead';
import DownloadTableRow from './DownloadTableRow';
import { columnLayoutAtom, moveColumn, visibleColumnsAtom } from '../stores/columnsStore';
import { tasksByIdAtom } from '../stores/downloadStore';
import { visibleTaskIdsAtom, viewAtom, canReorder, revealAtom } from '../stores/viewStore';
import TaskMenu, { type MenuAnchor } from './TaskMenu';
import { useSelectedDownload } from '../hooks/useSelectedDownload';
import { useDownloadActions } from '../hooks/useDownloadActions';
import { droppedBefore } from '../utils/downloadCalculations';
import { click, forMenu, neighbour, noSelection, step, within, type ClickMode } from '../utils/selection';
import { actionsFor } from '../utils/taskActions';
import { removingAtom } from './RemovePrompt';
import type { Task, TaskId } from '../backend';

interface DownloadTableProps {
  onActionError?: (message: string) => void;
}

/** Columns land among columns, rows among rows. */
const sameKind: CollisionDetection = (args) => {
  const dragsColumn = columnOf(args.active.id) !== null;
  return closestCenter({ ...args, droppableContainers: args.droppableContainers.filter((c) => (columnOf(c.id) !== null) === dragsColumn) });
};

// dnd-kit's own announcements are English and explain a keyboard drag this table does not have.
const silent = {
  announcements: { onDragStart: () => undefined, onDragOver: () => undefined, onDragEnd: () => undefined, onDragCancel: () => undefined },
  screenReaderInstructions: { draggable: '' },
};

/** The last `revealAtom` request scrolled to, so a remounted table does not scroll again. */
let revealed = 0;

const DownloadTable: React.FC<DownloadTableProps> = ({ onActionError }) => {
  const { t } = useTranslation();
  // Only the order of the shown tasks: progress re-renders the row of that task, not the table.
  const ids = useAtomValue(visibleTaskIdsAtom);
  const columns = useAtomValue(visibleColumnsAtom);
  const [{ order, widths, sort }, setLayout] = useAtom(columnLayoutAtom);
  // A sorted table does not show the queue, so its order cannot be dragged there.
  const sortable = canReorder(useAtomValue(viewAtom)) && sort === null;
  const { selection, setSelection, selectedTaskId } = useSelectedDownload();
  const selected = useMemo(() => new Set(selection.ids), [selection.ids]);
  const idsRef = useRef(ids);
  idsRef.current = ids;
  const [menu, setMenu] = useState<MenuAnchor | null>(null);
  const store = useStore();
  const setRemoving = useSetAtom(removingAtom);
  const actions = useDownloadActions();
  const container = useRef<HTMLDivElement>(null);
  const rowOf = (id: TaskId) => container.current?.querySelector<HTMLElement>(`[data-task-id="${CSS.escape(id)}"]`);
  /** The row the keyboard was last on; Tab comes back to it. */
  const [cursor, setCursor] = useState<TaskId | null>(null);
  const tabStop = cursor !== null && ids.includes(cursor) ? cursor : (selectedTaskId ?? ids[0]);
  // The menu is for the selection, or for the row alone if it was not selected.
  const handleContextMenu = useCallback(
    (id: string, x: number, y: number) => {
      setSelection((s) => forMenu(s, id));
      setMenu({ x, y });
    },
    [setSelection]
  );

  // Selected tasks that leave the view (finished, moved to another category) are deselected.
  useEffect(() => setSelection((s) => within(s, ids)), [ids, setSelection]);
  // The keyboard's row is gone. Removed by the user, the next one is selected already: go there.
  // Left on its own (finished, say), no other row takes its place: the next key could be Delete.
  useEffect(() => {
    if (cursor === null || ids.includes(cursor)) return;
    setCursor(null);
    if (document.activeElement !== document.body) return;
    const [next] = selection.ids.length === 1 && ids.includes(selection.ids[0]) ? selection.ids : [];
    (next ? rowOf(next) : container.current)?.focus();
  }, [ids, cursor, selection]);
  // The first selected download opens the detail panel, which may cover its row.
  useEffect(() => {
    if (selectedTaskId) rowOf(selectedTaskId)?.scrollIntoView({ block: 'nearest' });
  }, [selectedTaskId]);
  // A task to show (a clicked notification): scroll to its row once it is listed.
  const reveal = useAtomValue(revealAtom);
  useEffect(() => {
    if (!reveal || reveal.n === revealed || !ids.includes(reveal.id)) return;
    revealed = reveal.n;
    rowOf(reveal.id)?.scrollIntoView({ block: 'nearest' });
  }, [reveal, ids]);

  // Stable across renders so memoized rows skip re-rendering.
  const handleRowClick = useCallback(
    (taskId: string, mode: ClickMode) => setSelection((s) => click(s, taskId, mode, idsRef.current)),
    [setSelection]
  );
  /**
   * As in a file manager. Arrows, Home, End and Page keys select (Shift: a range; Ctrl: only
   * move); Ctrl+A all, Esc none. On the selected downloads, or the row the keyboard is on if it
   * is not selected: Enter opens, Space pauses or resumes, Delete removes, Shift+Delete asks
   * about the files too. The menu key is the browser's: it sends the row a right click.
   */
  const handleKeyDown = (e: React.KeyboardEvent) => {
    const target = e.target as Element;
    // The menu's keys bubble here through React, though it is not inside.
    if (!e.currentTarget.contains(target) || target.closest('thead')) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const at = target.closest<HTMLElement>('[data-task-id]')?.dataset.taskId ?? null;

    if (e.key === 'Escape') return setSelection(noSelection);
    if (e.key === 'a' && ctrl) {
      e.preventDefault();
      return setSelection({ ids: [...ids], anchor: ids[0] ?? null });
    }
    const to = step(ids, at, e.key);
    if (to !== null) {
      e.preventDefault();
      rowOf(to)?.focus();
      if (e.shiftKey) setSelection((s) => click({ ...s, anchor: s.anchor ?? at }, to, 'range', ids));
      else if (!ctrl) setSelection({ ids: [to], anchor: to });
      return;
    }

    const on = at === null || selection.ids.includes(at) ? selection.ids : [at];
    const tasks = on.map((id) => store.get(tasksByIdAtom)[id]).filter((task): task is Task => task !== undefined);
    if (tasks.length === 0) return;
    const act = (work: Promise<unknown>) => work.catch((error) => onActionError?.(error.message));
    const can = (action: 'pause' | 'resume') => tasks.filter((task) => actionsFor(task.state).includes(action));
    if (e.key === 'Delete') {
      if (e.shiftKey) return setRemoving(on);
      const next = neighbour(ids, on);
      act(actions.removeAll(tasks));
      if (next) rowOf(next)?.focus();
    }
    // A row's button that has the focus takes these itself.
    if (target.closest('button')) return;
    if (e.key === 'Enter' && tasks.length === 1 && tasks[0].state === 'completed') act(actions.openFile(tasks[0].id));
    if (e.key === ' ') {
      e.preventDefault(); // it would scroll
      if (ctrl) return at !== null ? setSelection((s) => click(s, at, 'toggle', ids)) : undefined;
      const pausable = can('pause');
      if (pausable.length > 0) act(Promise.all(pausable.map((task) => actions.pause(task.id))));
      else act(Promise.all(can('resume').map((task) => actions.resume(task.id))));
    }
  };

  // Drag a row to reorder; a short move first, so clicks still select.
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));
  const handleDragEnd = ({ active, over }: DragEndEvent) => {
    if (!over || active.id === over.id) return;
    const [column, target] = [columnOf(active.id), columnOf(over.id)];
    if (column && target) setLayout({ order: moveColumn(order, column, target) });
    if (column || !sortable) return;
    // The table shows the queue reversed. Taking another row's place is the same move either
    // way round, so work it out in queue order, which `move` speaks.
    const before = droppedBefore([...ids].reverse(), String(active.id), String(over.id));
    actions.move(String(active.id), before).catch((error) => onActionError?.(error.message));
  };

  // Empty state
  if (ids.length === 0) {
    return (
      <Box
        sx={{
          display: 'flex',
          justifyContent: 'center',
          alignItems: 'center',
          height: '100%',
          minHeight: 120,
        }}
      >
        <Typography variant="body2" color="text.secondary">
          {t('downloads.noTasks')}
        </Typography>
      </Box>
    );
  }

  return (
    <TableContainer
      ref={container}
      tabIndex={-1}
      onKeyDown={handleKeyDown}
      onFocus={(e) => {
        const id = (e.target as Element).closest<HTMLElement>('[data-task-id]')?.dataset.taskId;
        if (id) setCursor(id);
      }}
      // A row scrolled to stops below the header, which stays in place.
      sx={{ height: '100%', overflow: 'auto', scrollPaddingTop: 36, backgroundColor: 'background.paper', outline: 'none' }}
    >
      {/* Outside the table: the drag context puts its own elements around its children. */}
      <DndContext sensors={sensors} collisionDetection={sameKind} accessibility={silent} onDragEnd={handleDragEnd}>
        <Table stickyHeader role="grid" aria-multiselectable aria-label={t('downloads.list')}>
          <DownloadTableHead />
          <SortableContext items={ids} strategy={verticalListSortingStrategy}>
            <TableBody>
              {ids.map((id) => (
                <DownloadTableRow
                  key={id}
                  id={id}
                  isSelected={selected.has(id)}
                  tabStop={id === tabStop}
                  onClick={handleRowClick}
                  onActionError={onActionError}
                  onContextMenu={handleContextMenu}
                  sortable={sortable}
                  columns={columns}
                  widths={widths}
                />
              ))}
            </TableBody>
          </SortableContext>
        </Table>
      </DndContext>
      {menu && <TaskMenu anchor={menu} ids={selection.ids} onClose={() => setMenu(null)} onError={onActionError} />}
    </TableContainer>
  );
};

export default DownloadTable;
