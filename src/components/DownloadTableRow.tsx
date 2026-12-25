// Download table row component - single row in the download table
import React, { useMemo } from 'react';
import { useAtomValue } from 'jotai';
import { TableRow, TableCell, Chip, Box, LinearProgress, Tooltip, IconButton } from '@mui/material';
import CompleteIcon from '@mui/icons-material/CheckCircle';
import ErrorIcon from '@mui/icons-material/Error';
import DownloadingIcon from '@mui/icons-material/Download';
import PausedIcon from '@mui/icons-material/Pause';
import PendingIcon from '@mui/icons-material/Schedule';
import CancelledIcon from '@mui/icons-material/Cancel';
import ResumeIcon from '@mui/icons-material/PlayArrow';
import CancelIcon from '@mui/icons-material/Stop';
import RetryIcon from '@mui/icons-material/Replay';
import RemoveIcon from '@mui/icons-material/Close';
import DeleteFileIcon from '@mui/icons-material/DeleteOutlined';
import OpenFileIcon from '@mui/icons-material/OpenInNew';
import OpenFolderIcon from '@mui/icons-material/FolderOpenOutlined';
import SpeedLimitIcon from '@mui/icons-material/Speed';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { errorText } from '../utils/errors';
import type { Task, TaskId, TaskState } from '../backend';
import { taskAtom } from '../stores/downloadStore';
import type { ColumnKey } from '../stores/columnsStore';
import { useDownloadActions } from '../hooks/useDownloadActions';
import { useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { useNow } from '../hooks/useNow';
import { deadline, formatSpeed, formatTaskForTable } from '../utils/downloadCalculations';
import { formatAbsoluteTime } from '../utils/formatters';
import { useRelativeTime } from '../hooks/useRelativeTime';
import { clickMode, type ClickMode } from '../utils/selection';
import { actionsFor, type Action } from '../utils/taskActions';
import { useSetAtom } from 'jotai';
import { removingAtom } from './RemovePrompt';

interface RowProps {
  isSelected: boolean;
  onClick: (taskId: string, mode: ClickMode) => void;
  onActionError?: (message: string) => void;
  /** Right click: the menu for the selection. */
  onContextMenu?: (taskId: string, x: number, y: number) => void;
  /** The one row Tab goes to; the arrow keys go on from there. */
  tabStop: boolean;
  /** Drag to reorder (only where the whole queue is shown). */
  sortable?: boolean;
  /** The columns to show, in order. */
  columns: readonly ColumnKey[];
  widths: Record<ColumnKey, number>;
}


// Theme palette names only (see styles/theme.ts): running is info; completed, the normal end,
// is the brand but light (an outlined chip, a softer bar), so a finished list is not a wall of
// green and does not look disabled either.
const STATE_COLOR: Record<TaskState, 'default' | 'primary' | 'success' | 'error' | 'warning' | 'info'> = {
  scheduled: 'default',
  queued: 'default',
  running: 'info',
  paused: 'warning',
  completed: 'success',
  failed: 'error',
  cancelled: 'default',
};

const STATE_ICON: Record<TaskState, React.ReactElement> = {
  scheduled: <PendingIcon fontSize="small" />,
  queued: <PendingIcon fontSize="small" />,
  running: <DownloadingIcon fontSize="small" />,
  paused: <PausedIcon fontSize="small" />,
  completed: <CompleteIcon fontSize="small" />,
  failed: <ErrorIcon fontSize="small" />,
  cancelled: <CancelledIcon fontSize="small" />,
};

/** Waiting and cancelled bars stay neutral (`inherit` takes the grey set on the bar). */
const PROGRESS_COLOR: Record<TaskState, 'inherit' | 'success' | 'error' | 'warning' | 'info'> = {
  scheduled: 'inherit',
  queued: 'inherit',
  running: 'info',
  paused: 'warning',
  completed: 'success',
  failed: 'error',
  cancelled: 'inherit',
};


const ACTION_ICON: Record<Action, React.ReactElement> = {
  pause: <PausedIcon fontSize="small" />,
  resume: <ResumeIcon fontSize="small" />,
  cancel: <CancelIcon fontSize="small" />,
  retry: <RetryIcon fontSize="small" />,
  openFile: <OpenFileIcon fontSize="small" />,
  openFolder: <OpenFolderIcon fontSize="small" />,
  remove: <RemoveIcon fontSize="small" />,
  deleteFile: <DeleteFileIcon fontSize="small" />,
};

// Cells that change only with the task's state, not its progress. Memoized on primitive
// props so a progress tick skips them (with their tooltips and buttons) entirely.

const widthSx = (width: number) => ({ width, minWidth: width, maxWidth: width });

const FilenameCell = React.memo(({ name, width }: { name: string; width: number }) => (
  <TableCell sx={widthSx(width)}>
    <Tooltip title={name} arrow placement="top-start">
      <Box sx={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{name}</Box>
    </Tooltip>
  </TableCell>
));

const StatusCell = React.memo(
  ({ label, state, tooltip, width }: { label: string; state: TaskState; tooltip: string; width: number }) => (
    <TableCell sx={widthSx(width)}>
      <Tooltip title={tooltip} arrow>
        <Chip
          label={label}
          color={STATE_COLOR[state]}
          variant={state === 'completed' ? 'outlined' : 'filled'}
          size="small"
          icon={STATE_ICON[state]}
        />
      </Tooltip>
    </TableCell>
  ),
);

const ActionsCell = React.memo(
  ({ id, state, onActionError, width }: { id: TaskId; state: TaskState; onActionError?: (message: string) => void; width: number }) => {
    const { t } = useTranslation();
    const actions = useDownloadActions();
    const setRemoving = useSetAtom(removingAtom);
    const run = (action: Action) => (event: React.MouseEvent) => {
      event.stopPropagation(); // don't select the row
      if (action === 'deleteFile') setRemoving([id]);
      else actions[action](id).catch((error) => onActionError?.(error.message));
    };
    return (
      <TableCell align="center" sx={widthSx(width)}>
        {actionsFor(state).map((action) => (
          <Tooltip key={action} title={t(`downloads.actions.${action}`)} arrow>
            {/* Not Tab stops: the keyboard has these on the row itself and in its menu. */}
            <IconButton tabIndex={-1} onClick={run(action)} sx={{ p: '2px' }}>
              {ACTION_ICON[action]}
            </IconButton>
          </Tooltip>
        ))}
      </TableCell>
    );
  },
);

const CreatedCell = React.memo(({ createdAt, width }: { createdAt: string; width: number }) => {
  const { i18n } = useTranslation(); // re-render in the new language
  const ago = useRelativeTime(createdAt, i18n.language);
  return (
    <TableCell sx={widthSx(width)}>
      <Tooltip title={formatAbsoluteTime(createdAt)} arrow>
        <span>{ago}</span>
      </Tooltip>
    </TableCell>
  );
});

const TaskRow: React.FC<RowProps & { task: Task }> = React.memo(
  ({ task, isSelected, tabStop, onClick, onActionError, onContextMenu, sortable = true, columns, widths }) => {
    const { t } = useTranslation();
    const { listeners, setNodeRef, transform, transition, isDragging } = useSortable({
      id: task.id,
      attributes: { role: 'row' },
      disabled: !sortable,
    });
    const until = deadline(task);
    const displayData = formatTaskForTable(task, t, useNow(until !== null));
    // An automatic retry is coming: looks like a scheduled task, not a failure.
    const shownState: TaskState = task.state === 'failed' && until ? 'scheduled' : task.state;

    // One cell per column; the ones memoized above skip a progress tick.
    const cells: Record<ColumnKey, () => React.ReactNode> = {
      filename: () => (
        <FilenameCell name={displayData.filename} width={widths.filename} />
      ),
      fileSize: () => (
        <TableCell align="right" sx={widthSx(widths.fileSize)}>
          {displayData.filesizeFormatted}
        </TableCell>
      ),
      progress: () => (
        <TableCell sx={widthSx(widths.progress)}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Box sx={{ flex: 1 }}>
              <LinearProgress
                variant={task.total === null && task.state === 'running' ? 'indeterminate' : 'determinate'}
                value={displayData.progress}
                color={PROGRESS_COLOR[shownState]}
                sx={{ height: 4, color: 'text.disabled', '& .MuiLinearProgress-bar': { opacity: shownState === 'completed' ? 0.55 : 1 } }}
              />
            </Box>
            <Box sx={{ minWidth: 42, textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}>{displayData.progressFormatted}</Box>
          </Box>
        </TableCell>
      ),
      currentSpeed: () => (
        <TableCell align="right" sx={widthSx(widths.currentSpeed)}>
          {task.speedLimit !== null ? (
            <Tooltip title={t('downloads.limit', { speed: formatSpeed(task.speedLimit) })}>
              <Box component="span" sx={{ display: 'inline-flex', alignItems: 'center', gap: 0.5 }}>
                <SpeedLimitIcon sx={{ fontSize: 14, color: 'text.secondary' }} aria-label={t('downloads.limit', { speed: formatSpeed(task.speedLimit) })} />
                {displayData.speedFormatted}
              </Box>
            </Tooltip>
          ) : (
            displayData.speedFormatted
          )}
        </TableCell>
      ),
      status: () => (
        <StatusCell
          label={displayData.statusLabel}
          state={shownState}
          tooltip={statusTooltip(task, displayData.statusLabel, t)}
          width={widths.status}
        />
      ),
      actions: () => (
        <ActionsCell id={task.id} state={task.state} onActionError={onActionError} width={widths.actions} />
      ),
      createdAt: () => (
        <CreatedCell createdAt={task.createdAt} width={widths.createdAt} />
      ),
      timeRemaining: () => (
        <TableCell align="right" sx={widthSx(widths.timeRemaining)}>
          {displayData.remainingTimeFormatted}
        </TableCell>
      ),
    };

    return (
      <TableRow
        ref={setNodeRef}
        data-task-id={task.id}
        // Not dnd-kit's `attributes`: they describe a button to drag by keyboard, in English.
        {...listeners}
        tabIndex={tabStop ? 0 : -1}
        aria-selected={isSelected}
        // Without the progress: a screen reader would read the row again at each change.
        aria-label={`${displayData.filename}, ${displayData.statusLabel}`}
        hover
        selected={isSelected}
        onClick={(e) => onClick(task.id, clickMode(e))}
        onContextMenu={(e) => {
          e.preventDefault();
          onContextMenu?.(task.id, e.clientX, e.clientY);
        }}
        style={{ transform: CSS.Translate.toString(transform), transition }}
        sx={{
          cursor: 'pointer',
          // Shift-click selects rows, not text.
          userSelect: 'none',
          position: 'relative',
          zIndex: isDragging ? 1 : undefined,
          opacity: isDragging ? 0.8 : undefined,
          '&:focus-visible': { outline: 2, outlineColor: 'primary.main', outlineOffset: -2 },
          '&.Mui-selected': { backgroundColor: 'action.selected' },
          '&.Mui-selected:hover': { backgroundColor: 'action.selected' },
        }}
      >
        {columns.map((column) => (
          <React.Fragment key={column}>{cells[column]()}</React.Fragment>
        ))}
      </TableRow>
    );
  },
  (prev, next) =>
    // `rev` covers every state change; progress ticks change downloaded/total/speed.
    prev.task.rev === next.task.rev &&
    prev.task.downloaded === next.task.downloaded &&
    prev.task.total === next.task.total &&
    prev.task.speed === next.task.speed &&
    prev.isSelected === next.isSelected &&
    prev.onClick === next.onClick &&
    prev.onActionError === next.onActionError &&
    prev.onContextMenu === next.onContextMenu &&
    prev.tabStop === next.tabStop &&
    prev.sortable === next.sortable &&
    prev.columns === next.columns &&
    prev.widths === next.widths
);

TaskRow.displayName = 'TaskRow';

interface DownloadTableRowProps extends RowProps {
  id: TaskId;
}

/**
 * One row, subscribed to its own task: a progress tick re-renders this row only. The table
 * passes ids, never task objects.
 */
const DownloadTableRow: React.FC<DownloadTableRowProps> = React.memo(({ id, ...props }) => {
  const task = useAtomValue(useMemo(() => taskAtom(id), [id]));
  // Removed: the table drops the row on its next render.
  return task ? <TaskRow task={task} {...props} /> : null;
});
DownloadTableRow.displayName = 'DownloadTableRow';

function statusTooltip(task: Task, label: string, t: TFunction): string {
  if (task.error) return `${label}: ${errorText(task.error, t)}`;
  if (task.state === 'running' && task.phase?.kind === 'waiting' && task.phase.reason) return task.phase.reason;
  return '';
}

export default DownloadTableRow;
