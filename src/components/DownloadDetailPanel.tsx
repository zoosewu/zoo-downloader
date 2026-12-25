// Download detail panel component - displays detailed information for selected download
import React, { useState } from 'react';
import { Box, Paper, Tabs, Tab, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import type { Task } from '../backend';
import BasicInfoTab from './BasicInfoTab';
import ErrorInfoTab from './ErrorInfoTab';
import AdvancedInfoTab from './AdvancedInfoTab';
import SegmentVisualization from './SegmentVisualization';

const TABS: Array<{ label: string; Content: React.ComponentType<{ task: Task }> }> = [
  { label: 'downloads.details.basicInfo', Content: BasicInfoTab },
  { label: 'downloads.details.segmentVisualization', Content: SegmentVisualization },
  { label: 'downloads.details.errorInfo', Content: ErrorInfoTab },
  { label: 'downloads.details.advancedInfo', Content: AdvancedInfoTab },
];

interface DownloadDetailPanelProps {
  task: Task | null;
}

/**
 * Download detail panel with tabs for different types of information
 * Displays below the download table when a task is selected
 */
const DownloadDetailPanel: React.FC<DownloadDetailPanelProps> = ({ task }) => {
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState(0);

  // Reset to first tab when task changes
  React.useEffect(() => {
    setActiveTab(0);
  }, [task?.id]);

  // Handle tab change
  const handleTabChange = (_event: React.SyntheticEvent, newValue: number) => {
    setActiveTab(newValue);
  };

  const { Content } = TABS[activeTab];

  // No task selected - show empty state
  if (!task) {
    return (
      <Paper
        sx={{
          height: '100%',
          display: 'flex',
          justifyContent: 'center',
          alignItems: 'center',
        }}
      >
        <Typography variant="body2" color="text.secondary">
          {t('downloads.details.selectItem')}
        </Typography>
      </Paper>
    );
  }

  return (
    <Paper
      elevation={0}
      sx={{
        width: '100%',
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
      }}
    >
      {/* Tabs Header - Fixed at top */}
      <Box sx={{ borderBottom: 1, borderColor: 'divider', flexShrink: 0 }}>
        <Tabs
          value={activeTab}
          onChange={handleTabChange}
          aria-label={t('downloads.details.title')}
          sx={{ paddingX: 1 }}
        >
          {TABS.map(({ label }, i) => (
            <Tab key={label} label={t(label)} id={`detail-tab-${i}`} aria-controls="detail-panel" />
          ))}
        </Tabs>
      </Box>

      {/* Tab Content - Scrollable */}
      <Box role="tabpanel" id="detail-panel" aria-labelledby={`detail-tab-${activeTab}`} sx={{ flex: 1, overflow: 'auto' }}>
        <Content task={task} />
      </Box>
    </Paper>
  );
};

export default DownloadDetailPanel;
