// Settings → Network: the adapter downloads leave from, and the proxies they may go through
// (mode, health, list actions). Colors come from the theme palette.
import { useEffect, useState } from 'react';
import { useAtom, useAtomValue, useSetAtom } from 'jotai';
import { open } from '@tauri-apps/plugin-dialog';
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  IconButton,
  LinearProgress,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import Toast, { type ToastMessage } from './Toast';
import ImportIcon from '@mui/icons-material/Upload';
import ResetIcon from '@mui/icons-material/RestartAlt';
import ClearIcon from '@mui/icons-material/DeleteSweep';
import RemoveIcon from '@mui/icons-material/DeleteOutlined';
import {
  proxyListAtom,
  proxyStatsAtom,
  proxyLoadingAtom,
  proxyErrorAtom,
  loadProxyListAtom,
  importProxyListAtom,
  removeProxyAtom,
  clearAllProxiesAtom,
  resetFailedProxiesAtom,
} from '../stores/proxyStore';
import { backend, type Adapter, type ProxyInfo, type ProxyStatus } from '../backend';
import { useTranslation } from 'react-i18next';
import { settingsAtom } from '../stores/settingsStore';
import { useUpdateSettings } from '../hooks/useUpdateSettings';
import { SectionedPanel, SettingRow, SettingsGroup } from './settings/layout';
import { ChoiceField } from './settings/fields';

export default function NetworkSettings() {
  const { t } = useTranslation();
  return (
    <SectionedPanel
      id="network"
      sections={[
        { id: 'adapter', label: t('network.adapter.title'), content: <AdapterChoice /> },
        { id: 'proxy', label: t('network.proxy.title'), content: <Proxies /> },
      ]}
    />
  );
}

/** The address connections leave from, as the backend picks it: IPv4 first. */
const used = (adapter: Adapter) => adapter.addresses.find((a) => !a.includes(':')) ?? adapter.addresses[0];

/** Which network adapter downloads and site modules leave from. */
function AdapterChoice() {
  const { t } = useTranslation();
  const chosen = useAtomValue(settingsAtom).networkAdapter;
  const update = useUpdateSettings();
  const [adapters, setAdapters] = useState<Adapter[] | null>(null);

  useEffect(() => {
    backend.network.adapters().then(setAdapters, () => setAdapters([]));
  }, []);

  // The chosen one stays listed while it is gone, so the choice is never changed silently.
  const gone = chosen !== '' && adapters !== null && !adapters.some((a) => a.name === chosen);
  const options = [
    { value: '', label: t('network.adapter.auto') },
    ...(adapters ?? []).map((a) => ({ value: a.name, label: `${a.name}（${used(a)}）` })),
    ...(gone ? [{ value: chosen, label: t('network.adapter.gone', { name: chosen }) }] : []),
  ];

  return (
    <SettingsGroup>
      <SettingRow
        label={t('network.adapter.label')}
        description={chosen ? t('network.adapter.strict') : undefined}
        control={<ChoiceField value={chosen} minWidth={280} onChange={(next) => update({ networkAdapter: next })} options={options} />}
      />
    </SettingsGroup>
  );
}

type Mode = 'off' | 'fallback' | 'only';

/** Whether downloads go through the proxies, and what happens when none of them works. */
function ProxyMode() {
  const { t } = useTranslation();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const mode: Mode = !settings.enableProxy ? 'off' : settings.proxyFallbackDirect ? 'fallback' : 'only';
  return (
    <SettingsGroup>
      <SettingRow
        label={t('proxy.mode.label')}
        description={mode === 'only' ? t('proxy.mode.onlyHint') : undefined}
        control={
          <ChoiceField<Mode>
            value={mode}
            minWidth={280}
            onChange={(next) => update({ enableProxy: next !== 'off', proxyFallbackDirect: next !== 'only' })}
            options={[
              { value: 'off', label: t('proxy.mode.off') },
              { value: 'fallback', label: t('proxy.mode.fallback') },
              { value: 'only', label: t('proxy.mode.only') },
            ]}
          />
        }
      />
    </SettingsGroup>
  );
}

const STATUS_COLOR: Record<ProxyStatus, 'success' | 'warning' | 'error' | 'info' | 'default'> = {
  unknown: 'default',
  verifying: 'info',
  active: 'success',
  failed: 'warning',
  blacklisted: 'error',
};

const TYPE_LABEL: Record<ProxyInfo['proxyType'], string> = { http: 'HTTP', socks5: 'SOCKS5', socks5h: 'SOCKS5h' };

const healthColor = (score: number) => (score >= 80 ? 'success' : score >= 60 ? 'warning' : 'error');

const formatTime = (timestamp: string | null, locale: string) =>
  timestamp ? new Date(timestamp).toLocaleString(locale, { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' }) : '-';

interface Confirm {
  text: string;
  action: () => Promise<unknown>;
}

function Proxies() {
  const { t, i18n } = useTranslation();
  const [proxies] = useAtom(proxyListAtom);
  const stats = useAtomValue(proxyStatsAtom);
  const loading = useAtomValue(proxyLoadingAtom);
  const error = useAtomValue(proxyErrorAtom);

  const loadProxyList = useSetAtom(loadProxyListAtom);
  const importProxyList = useSetAtom(importProxyListAtom);
  const removeProxy = useSetAtom(removeProxyAtom);
  const clearAllProxies = useSetAtom(clearAllProxiesAtom);
  const resetFailedProxies = useSetAtom(resetFailedProxiesAtom);

  const [notice, setNotice] = useState<ToastMessage | null>(null);
  const [confirm, setConfirm] = useState<Confirm | null>(null);

  // The list follows the backend while the page is open: health and counters change with
  // every request through a proxy.
  useEffect(() => {
    loadProxyList();
    let stop: (() => void) | undefined;
    let disposed = false;
    backend.events.onProxiesChanged(() => loadProxyList()).then((u) => (disposed ? u() : (stop = u)));
    return () => {
      disposed = true;
      stop?.();
    };
  }, [loadProxyList]);

  const run = async (action: () => Promise<unknown>, failure: string) => {
    try {
      await action();
    } catch (e) {
      setNotice({ severity: 'error', text: `${failure}: ${e instanceof Error ? e.message : String(e)}` });
    }
  };

  const handleImport = () =>
    run(async () => {
      const file = await open({ filters: [{ name: 'Text', extensions: ['txt'] }] });
      if (!file) return;
      const result = await importProxyList(file);
      const parts = [t('proxy.imported', { count: result.added })];
      if (result.duplicates > 0) parts.push(t('proxy.duplicates', { count: result.duplicates }));
      if (result.invalid.length > 0) {
        const [line, why] = result.invalid[0];
        parts.push(t('proxy.invalid', { count: result.invalid.length, line, why }));
      }
      setNotice({ severity: result.invalid.length > 0 ? 'warning' : 'success', text: parts.join(t('proxy.separator')) });
    }, t('proxy.importFailed'));

  const ask = (text: string, action: () => Promise<unknown>, failure: string) =>
    setConfirm({ text, action: () => run(action, failure) });

  const statItems: Array<[string, number | string, string?]> = [
    [t('proxy.stats.total'), stats.total],
    [t('proxy.stats.active'), stats.active, 'success.main'],
    [t('proxy.stats.failed'), stats.failed, 'warning.main'],
    [t('proxy.stats.blacklisted'), stats.blacklisted, 'error.main'],
    [t('proxy.stats.health'), stats.avgHealth.toFixed(1)],
  ];

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1.5 }}>
      <ProxyMode />
      <Box sx={{ display: 'flex', gap: 3, flexWrap: 'wrap' }}>
        {statItems.map(([label, value, color]) => (
          <Box key={label}>
            <Typography variant="caption" color="text.secondary" component="div">
              {label}
            </Typography>
            <Typography variant="h6" sx={{ color, fontVariantNumeric: 'tabular-nums', lineHeight: 1.3 }}>
              {value}
            </Typography>
          </Box>
        ))}
      </Box>

      <Box sx={{ display: 'flex', gap: 0.5, flexWrap: 'wrap' }}>
        <Button variant="contained" startIcon={<ImportIcon fontSize="small" />} onClick={handleImport} disabled={loading}>
          {t('proxy.import')}
        </Button>
        <Button
          color="inherit"
          startIcon={<ResetIcon fontSize="small" />}
          disabled={loading || stats.failed === 0}
          onClick={() => ask(t('proxy.resetConfirm'), () => resetFailedProxies(), t('proxy.resetFailed'))}
        >
          {t('proxy.reset')}
        </Button>
        <Button
          color="error"
          startIcon={<ClearIcon fontSize="small" />}
          disabled={loading || proxies.length === 0}
          onClick={() => ask(t('proxy.clearConfirm', { count: proxies.length }), () => clearAllProxies(), t('proxy.clearFailed'))}
        >
          {t('proxy.clear')}
        </Button>
      </Box>

      {error && <Alert severity="error">{error}</Alert>}
      {/* Always there, shown only while loading: the table below never moves. */}
      <LinearProgress sx={{ visibility: loading ? 'visible' : 'hidden' }} />

      {!loading && proxies.length === 0 ? (
        <Box sx={{ py: 4, textAlign: 'center' }}>
          <Typography variant="body2" color="text.secondary">
            {t('proxy.empty')}
          </Typography>
          <Typography variant="caption" color="text.secondary" component="div" sx={{ mt: 1, fontFamily: 'Consolas, monospace' }}>
            host:port · host:port:user:password · socks5://user:password@host:port
          </Typography>
        </Box>
      ) : (
        <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1, overflow: 'auto' }}>
          <Table stickyHeader>
            <TableHead>
              <TableRow>
                <TableCell>{t('proxy.column.address')}</TableCell>
                <TableCell>{t('proxy.column.status')}</TableCell>
                <TableCell sx={{ width: 140 }}>{t('proxy.column.health')}</TableCell>
                <TableCell align="right">{t('proxy.column.requests')}</TableCell>
                <TableCell align="right">{t('proxy.column.latency')}</TableCell>
                <TableCell>{t('proxy.column.lastUsed')}</TableCell>
                <TableCell sx={{ width: 36 }} />
              </TableRow>
            </TableHead>
            <TableBody>
              {proxies.map((proxy) => {
                const health = proxy.healthScore * 100;
                return (
                  <TableRow key={proxy.id} hover>
                    <TableCell sx={{ fontFamily: 'Consolas, monospace', fontSize: '0.75rem' }}>
                      {proxy.proxyType !== 'http' && (
                        <Box component="span" sx={{ color: 'text.secondary', mr: 1 }}>
                          {TYPE_LABEL[proxy.proxyType]}
                        </Box>
                      )}
                      {proxy.username && `${proxy.username}@`}
                      {proxy.host}:{proxy.port}
                    </TableCell>
                    <TableCell>
                      <Chip label={t(`proxy.status.${proxy.status}`)} color={STATUS_COLOR[proxy.status]} variant="outlined" />
                    </TableCell>
                    <TableCell>
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <LinearProgress variant="determinate" value={health} color={healthColor(health)} sx={{ flex: 1, height: 4 }} />
                        <Typography variant="caption" sx={{ minWidth: 24, textAlign: 'right' }}>
                          {health.toFixed(0)}
                        </Typography>
                      </Box>
                    </TableCell>
                    <TableCell align="right" sx={{ fontVariantNumeric: 'tabular-nums' }}>
                      <Box component="span" sx={{ color: 'success.main' }}>
                        {proxy.successfulRequests}
                      </Box>
                      {' / '}
                      <Box component="span" sx={{ color: 'error.main' }}>
                        {proxy.failedRequests}
                      </Box>
                    </TableCell>
                    <TableCell align="right">{proxy.avgLatencyMs.toFixed(0)} ms</TableCell>
                    <TableCell sx={{ color: 'text.secondary' }}>{formatTime(proxy.lastUsed, i18n.language)}</TableCell>
                    <TableCell padding="none">
                      <Tooltip title={t('proxy.remove')}>
                        <IconButton
                          aria-label={t('proxy.remove')}
                          disabled={loading}
                          onClick={() => ask(t('proxy.removeConfirm'), () => removeProxy(proxy.id), t('proxy.removeFailed'))}
                        >
                          <RemoveIcon fontSize="small" />
                        </IconButton>
                      </Tooltip>
                    </TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </Box>
      )}

      <Dialog open={!!confirm} onClose={() => setConfirm(null)}>
        <DialogContent>
          <DialogContentText>{confirm?.text}</DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" onClick={() => setConfirm(null)}>
            {t('common.cancel')}
          </Button>
          <Button
            variant="contained"
            color="error"
            onClick={() => {
              const action = confirm!.action;
              setConfirm(null);
              action();
            }}
          >
            {t('proxy.confirm')}
          </Button>
        </DialogActions>
      </Dialog>
      <Toast message={notice} onClose={() => setNotice(null)} />
    </Box>
  );
}
