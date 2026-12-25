// Settings → Downloads → Sites: how downloads from particular sites are made. The first setting
// whose site matches a download applies; the order is changed from each row's menu.
import { useState } from 'react';
import { Box, Button, IconButton, ListItemButton, Menu, MenuItem, Typography } from '@mui/material';
import AddIcon from '@mui/icons-material/Add';
import MoreIcon from '@mui/icons-material/MoreVert';
import { useAtom } from 'jotai';
import { useTranslation } from 'react-i18next';
import { backend, type SiteSetting } from '../backend';
import { settingsAtom } from '../stores/settingsStore';
import { SettingsGroup } from './settings/layout';
import SiteSettingDialog from './SiteSettingDialog';
import { KB, MB } from '../utils/siteSettings';

const NEW: SiteSetting = {
  id: '',
  site: '',
  userAgent: '',
  headers: [],
  connections: null,
  maxRequest: null,
  proxy: { mode: 'default' },
  speedLimit: null,
};

export default function SiteSettings() {
  const { t } = useTranslation();
  const [settings, setSettings] = useAtom(settingsAtom);
  const [editing, setEditing] = useState<SiteSetting | null>(null);
  const [menu, setMenu] = useState<{ at: HTMLElement; index: number } | null>(null);
  const all = settings.siteSettings;

  // Saved directly (not through the settings queue): the dialog shows the backend's refusal.
  const save = async (next: SiteSetting[]) => setSettings(await backend.settings.update({ ...settings, siteSettings: next }));
  const upsert = (s: SiteSetting) => save(all.some((x) => x.id === s.id) ? all.map((x) => (x.id === s.id ? s : x)) : [...all, s]);
  const move = (index: number, by: number) => {
    const next = [...all];
    [next[index], next[index + by]] = [next[index + by], next[index]];
    return next;
  };
  const act = (work: () => SiteSetting[] | void) => {
    const next = work();
    setMenu(null);
    if (next) save(next).catch(() => {});
  };

  const summary = (s: SiteSetting) => {
    const parts = [
      s.userAgent && 'User-Agent',
      s.headers.length > 0 && t('settings.sites.headerCount', { count: s.headers.length }),
      s.connections !== null && t('settings.sites.connectionCount', { count: s.connections }),
      s.maxRequest !== null && t('settings.sites.requestSize', { size: Math.round(s.maxRequest / MB) }),
      s.proxy.mode === 'direct' && t('settings.sites.proxyDirect'),
      s.proxy.mode === 'pool' && t('settings.sites.proxyPool'),
      s.proxy.mode === 'only' && t('settings.sites.proxyOne'),
      s.speedLimit !== null && `${Math.round(s.speedLimit / KB)} KB/s`,
    ].filter(Boolean);
    return parts.length > 0 ? parts.join(' · ') : t('settings.sites.nothing');
  };

  return (
    <>
      {all.length > 0 && (
        <SettingsGroup>
          {all.map((s, index) => (
            <Box key={s.id} sx={{ display: 'flex', alignItems: 'center', pr: 1 }}>
              <ListItemButton onClick={() => setEditing(s)} sx={{ py: 1.25, px: 2 }}>
                <Box sx={{ minWidth: 0 }}>
                  <Typography variant="body2" noWrap>
                    {s.site}
                  </Typography>
                  <Typography variant="caption" color="text.secondary" component="div" noWrap>
                    {summary(s)}
                  </Typography>
                </Box>
              </ListItemButton>
              <IconButton aria-label={t('settings.sites.more', { site: s.site })} onClick={(e) => setMenu({ at: e.currentTarget, index })}>
                <MoreIcon fontSize="small" />
              </IconButton>
            </Box>
          ))}
        </SettingsGroup>
      )}
      {all.length === 0 && (
        <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
          {t('settings.sites.empty')}
        </Typography>
      )}
      <Button startIcon={<AddIcon />} onClick={() => setEditing(NEW)}>
        {t('settings.sites.add')}
      </Button>

      <Menu anchorEl={menu?.at} open={menu !== null} onClose={() => setMenu(null)} slotProps={{ list: { dense: true } }}>
        <MenuItem onClick={() => act(() => setEditing(all[menu!.index]))}>{t('settings.sites.editAction')}</MenuItem>
        <MenuItem disabled={menu?.index === 0} onClick={() => act(() => move(menu!.index, -1))}>
          {t('categories.moveUp')}
        </MenuItem>
        <MenuItem disabled={menu?.index === all.length - 1} onClick={() => act(() => move(menu!.index, 1))}>
          {t('categories.moveDown')}
        </MenuItem>
        <MenuItem onClick={() => act(() => all.filter((_, i) => i !== menu!.index))}>{t('settings.sites.deleteAction')}</MenuItem>
      </Menu>

      <SiteSettingDialog setting={editing} onClose={() => setEditing(null)} onSave={upsert} />
    </>
  );
}
