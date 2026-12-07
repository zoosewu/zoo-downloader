// Links from web pages (zoo-downloader://): add a module source, or install a module from one.
// Any page can send them, so a source that is not added yet is shown first and added only when
// the user agrees; installing then goes through the usual consent. Afterwards the settings'
// "Site modules" tab shows the result.
import { useCallback, useEffect, useRef, useState } from 'react';
import { Alert, Button, Dialog, DialogActions, DialogContent, DialogTitle } from '@mui/material';
import { useSetAtom } from 'jotai';
import { useTranslation } from 'react-i18next';
import { backend, type DeepLinkRequest, type SourceInfo } from '../../backend';
import { useSiteModules } from '../../hooks/useSiteModules';
import { currentPageAtom, MODULES_SETTINGS_TAB, settingsTabAtom } from '../../stores/navigationStore';
import DialogError from '../DialogError';
import PropertyList from '../PropertyList';
import Toast, { type ToastMessage } from '../Toast';
import { useInstall } from './ConsentDialog';

export default function DeepLinkDialog() {
  const { t } = useTranslation();
  const [queue, setQueue] = useState<DeepLinkRequest[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const { installed, loaded } = useSiteModules();
  const setPage = useSetAtom(currentPageAtom);
  const setTab = useSetAtom(settingsTabAtom);
  const fail = useCallback((text: string) => setToast({ severity: 'error', text }), []);
  const { install, dialog: consent } = useInstall(fail);

  useEffect(() => {
    const take = () =>
      backend.deepLinks
        .take()
        .then((links) => links.length > 0 && setQueue((q) => [...q, ...links]))
        .catch(() => {});
    let stop: (() => void) | undefined;
    let disposed = false;
    backend.events.onDeepLink(take).then((u) => (disposed ? u() : (stop = u)));
    take(); // the link that started the app
    return () => {
      disposed = true;
      stop?.();
    };
  }, []);

  const showModules = useCallback(() => {
    setTab(MODULES_SETTINGS_TAB);
    setPage('settings');
  }, [setPage, setTab]);

  /** With the source added: install the module, or say it is there already. */
  const installFrom = useCallback(
    async (source: SourceInfo, module: string) => {
      const key = `${module}@${source.name}`;
      showModules();
      if (!source.modules.some((m) => m.id === module)) {
        fail(t('deepLink.notInSource', { module, source: source.location }));
        return;
      }
      const current = installed.find((m) => m.key === key);
      if (current && !current.update && !current.missing) {
        setToast({ severity: 'info', text: t('deepLink.alreadyInstalled', { name: current.name }) });
        return;
      }
      await install(key);
    },
    [fail, install, installed, showModules, t],
  );

  const next = () => {
    setQueue((q) => q.slice(1));
    setError(null);
  };

  // Links whose source is added already need no question of their own.
  const head = queue[0];
  const handled = useRef<DeepLinkRequest>(undefined);
  useEffect(() => {
    // Once the installed modules are known; and once per link (effects may run twice).
    if (!head?.added || !loaded || handled.current === head) return;
    handled.current = head;
    const { link, added } = head;
    setQueue((q) => q.slice(1));
    if (link.kind === 'install') {
      installFrom(added, link.module);
    } else {
      showModules();
      setToast({ severity: 'info', text: t('deepLink.alreadyAdded', { name: added.name }) });
    }
  }, [head, loaded, installFrom, showModules, t]);

  const accept = async () => {
    if (!head) return;
    setBusy(true);
    setError(null);
    try {
      const source = await backend.modules.addSource(head.link.source);
      next();
      if (head.link.kind === 'install') await installFrom(source, head.link.module);
      else {
        showModules();
        setToast({ severity: 'success', text: t('deepLink.added', { name: source.name }) });
      }
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const asking = head && !head.added ? head.link : null;
  return (
    <>
      {asking && (
        <Dialog open onClose={busy ? undefined : next} maxWidth="sm" fullWidth>
          <DialogTitle>{t(asking.kind === 'install' ? 'deepLink.installTitle' : 'deepLink.addSourceTitle')}</DialogTitle>
          <DialogContent>
            <PropertyList
              items={[
                asking.kind === 'install' && { label: t('deepLink.module'), value: asking.module, mono: true },
                { label: t('deepLink.source'), value: asking.source, mono: true },
              ]}
            />
            <Alert severity="warning" sx={{ mt: 2 }}>
              {t(asking.kind === 'install' ? 'deepLink.installAddsSource' : 'deepLink.notOfficial')}
            </Alert>
          </DialogContent>
          <DialogActions>
            <DialogError error={error} />
            <Button onClick={next} disabled={busy}>
              {t('common.cancel')}
            </Button>
            <Button variant="contained" onClick={accept} disabled={busy}>
              {t(asking.kind === 'install' ? 'deepLink.continue' : 'deepLink.addSource')}
            </Button>
          </DialogActions>
        </Dialog>
      )}
      {consent}
      <Toast message={toast} onClose={() => setToast(null)} />
    </>
  );
}
