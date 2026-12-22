// Create or edit a site setting: which site, and what its downloads do differently. Blank
// fields keep the global settings.
import React, { useEffect, useState } from 'react';
import { Button, Dialog, DialogActions, DialogContent, DialogTitle, MenuItem, Stack, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
import DialogError from './DialogError';
import { backend, type ProxyInfo, type SiteProxy, type SiteSetting } from '../backend';
import { KB, MB, parseHeaders, proxyValue, showHeaders, toProxy } from '../utils/siteSettings';

interface Props {
  /** `null`: closed. A setting without an id is a new one. */
  setting: SiteSetting | null;
  onClose: () => void;
  /** Throws the backend's message for an invalid setting. */
  onSave: (setting: SiteSetting) => Promise<void>;
}

/** A whole number above zero, or blank for none; anything else is kept as typed and refused. */
const count = (text: string): number | null | undefined => {
  if (text.trim() === '') return null;
  const n = Number(text);
  return Number.isInteger(n) && n > 0 ? n : undefined;
};

const SiteSettingDialog: React.FC<Props> = ({ setting, onClose, onSave }) => {
  const { t } = useTranslation();
  const [site, setSite] = useState('');
  const [userAgent, setUserAgent] = useState('');
  const [headers, setHeaders] = useState('');
  const [connections, setConnections] = useState('');
  const [maxRequest, setMaxRequest] = useState('');
  const [proxy, setProxy] = useState('default');
  const [speed, setSpeed] = useState('');
  const [proxies, setProxies] = useState<ProxyInfo[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!setting) return;
    setSite(setting.site);
    setUserAgent(setting.userAgent);
    setHeaders(showHeaders(setting.headers));
    setConnections(setting.connections?.toString() ?? '');
    setMaxRequest(setting.maxRequest === null ? '' : String(Math.round(setting.maxRequest / MB)));
    setProxy(proxyValue(setting.proxy));
    setSpeed(setting.speedLimit === null ? '' : String(Math.round(setting.speedLimit / KB)));
    setError(null);
    backend.proxies.list().then(setProxies, () => setProxies([]));
  }, [setting]);

  const save = async () => {
    const numbers = { connections: count(connections), maxRequest: count(maxRequest), speed: count(speed) };
    const parsed = parseHeaders(headers);
    if (Object.values(numbers).includes(undefined)) return setError(t('settings.sites.badNumber'));
    if (parsed === null) return setError(t('settings.sites.badHeaders'));
    setSaving(true);
    setError(null);
    try {
      await onSave({
        id: setting?.id || crypto.randomUUID(),
        site: site.trim(),
        userAgent: userAgent.trim(),
        headers: parsed,
        connections: numbers.connections ?? null,
        maxRequest: numbers.maxRequest == null ? null : numbers.maxRequest * MB,
        proxy: toProxy(proxy) satisfies SiteProxy,
        speedLimit: numbers.speed == null ? null : numbers.speed * KB,
      });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  const keep = t('settings.sites.keep');
  const field = { slotProps: { inputLabel: { shrink: true }, htmlInput: { spellCheck: false } } } as const;
  // A proxy removed from the list since: still shown, so saving does not change it silently.
  const missing = proxy.startsWith('only:') && !proxies.some((p) => `only:${p.id}` === proxy);

  return (
    <Dialog open={!!setting} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>{setting?.id ? t('settings.sites.edit') : t('settings.sites.add')}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <TextField
            label={t('settings.sites.site')}
            value={site}
            placeholder="example.com、*.example.com"
            onChange={(e) => setSite(e.target.value)}
            autoFocus
            {...field}
          />
          <TextField label="User-Agent" value={userAgent} placeholder={keep} onChange={(e) => setUserAgent(e.target.value)} {...field} />
          <TextField
            label={t('settings.sites.headers')}
            value={headers}
            placeholder="Referer: https://example.com/"
            onChange={(e) => setHeaders(e.target.value)}
            multiline
            minRows={2}
            {...field}
          />
          <Stack direction="row" spacing={2}>
            <TextField
              label={t('settings.sites.connections')}
              value={connections}
              placeholder={keep}
              onChange={(e) => setConnections(e.target.value)}
              fullWidth
              {...field}
            />
            <TextField
              label={t('settings.sites.maxRequest')}
              value={maxRequest}
              placeholder={keep}
              onChange={(e) => setMaxRequest(e.target.value)}
              fullWidth
              {...field}
            />
            <TextField
              label={t('settings.sites.speedLimit')}
              value={speed}
              placeholder={t('settings.unlimited')}
              onChange={(e) => setSpeed(e.target.value)}
              fullWidth
              {...field}
            />
          </Stack>
          <TextField select label={t('settings.sites.proxy')} value={proxy} onChange={(e) => setProxy(e.target.value)} {...field}>
            <MenuItem value="default">{keep}</MenuItem>
            <MenuItem value="direct">{t('settings.sites.proxyDirect')}</MenuItem>
            <MenuItem value="pool">{t('settings.sites.proxyPool')}</MenuItem>
            {proxies.map((p) => (
              <MenuItem key={p.id} value={`only:${p.id}`}>
                {t('settings.sites.proxyOnly', { proxy: `${p.host}:${p.port}` })}
              </MenuItem>
            ))}
            {missing && <MenuItem value={proxy}>{t('settings.sites.proxyGone')}</MenuItem>}
          </TextField>
        </Stack>
      </DialogContent>
      <DialogActions>
        <DialogError error={error} />
        <Button onClick={onClose}>{t('common.cancel')}</Button>
        <Button variant="contained" onClick={save} disabled={saving || !site.trim()}>
          {t('common.save')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default SiteSettingDialog;
