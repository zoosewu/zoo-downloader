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
import { useAtom, useAtomValue } from 'jotai';
import DownloadTableHead, { columnOf } from './DownloadTableHead';
import DownloadTableRow from './DownloadTableRow';
import { columnLayoutAtom, moveColumn, visibleColumnsAtom } from '../stores/columnsStore';
import { visibleTaskIdsAtom, viewAtom, canReorder, revealAtom } from '../stores/viewStore';
import TaskMenu, { type MenuAnchor } from './TaskMenu';
import { useSelectedDownload } from '../hooks/useSelectedDownload';
import { useDownloadActions } from '../hooks/useDownloadActions';
import { droppedBefore } from '../utils/downloadCalculations';
import { click, forMenu, noSelection, within, type ClickMode } from '../utils/selection';

interface DownloadTableProps {
  onActionError?: (message: string) => void;
}

/** Columns land among columns, rows among rows. */
const sameKind: CollisionDetection = (args) => {
  const dragsColumn = columnOf(args.active.id) !== null;
  return closestCenter({ ...args, droppableContainers: args.droppableContainers.filter((c) => (columnOf(c.id) !== null) === dragsColumn) });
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
  const { selection, setSelection } = useSelectedDownload();
  const selected = useMemo(() => new Set(selection.ids), [selection.ids]);
  const idsRef = useRef(ids);
  idsRef.current = ids;
  const [menu, setMenu] = useState<MenuAnchor | null>(null);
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
  // A task to show (a clicked notification): scroll to its row once it is listed.
  const reveal = useAtomValue(revealAtom);
  useEffect(() => {
    if (!reveal || reveal.n === revealed || !ids.includes(reveal.id)) return;
    revealed = reveal.n;
    document.querySelector(`[data-task-id="${CSS.escape(reveal.id)}"]`)?.scrollIntoView({ block: 'nearest' });
  }, [reveal, ids]);

  // Stable across renders so memoized rows skip re-rendering.
  const handleRowClick = useCallback(
    (taskId: string, mode: ClickMode) => setSelection((s) => click(s, taskId, mode, idsRef.current)),
    [setSelection]
  );
  // Esc clears the selection, Ctrl+A selects every shown download.
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') setSelection(noSelection);
    else if (e.key === 'a' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      setSelection({ ids: [...ids], anchor: ids[0] ?? null });
    }
  };

  // Drag a row to reorder; a short move first, so clicks still select.
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));
  const { move } = useDownloadActions();
  const handleDragEnd = ({ active, over }: DragEndEvent) => {
    if (!over || active.id === over.id) return;
    const [column, target] = [columnOf(active.id), columnOf(over.id)];
    if (column && target) setLayout({ order: moveColumn(order, column, target) });
    if (column || !sortable) return;
    // The table shows the queue reversed. Taking another row's place is the same move either
    // way round, so work it out in queue order, which `move` speaks.
    const before = droppedBefore([...ids].reverse(), String(active.id), String(over.id));
    move(String(active.id), before).catch((error) => onActionError?.(error.message));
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
      tabIndex={-1}
      onKeyDown={handleKeyDown}
      sx={{ height: '100%', overflow: 'auto', backgroundColor: 'background.paper', outline: 'none' }}
    >
      {/* Outside the table: the drag context puts its own elements around its children. */}
      <DndContext sensors={sensors} collisionDetection={sameKind} onDragEnd={handleDragEnd}>
        <Table stickyHeader aria-label="download table">
          <DownloadTableHead />
          <SortableContext items={ids} strategy={verticalListSortingStrategy}>
            <TableBody>
              {ids.map((id) => (
                <DownloadTableRow
                  key={id}
                  id={id}
                  isSelected={selected.has(id)}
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
