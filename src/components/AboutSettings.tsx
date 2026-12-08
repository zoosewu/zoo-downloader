// Settings → About, the last tab (zoo-release docs/UI.md §2): the version and its update status,
// "check for updates", automatic checks, links, and the author's other projects.
import { useEffect, useState } from 'react';
import { Box, Button, ButtonBase, Checkbox, CircularProgress, Divider, FormControlLabel, Link, Paper, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAtomValue } from 'jotai';
import { settingsAtom } from '../stores/settingsStore';
import { updateStateAtom, useAppUpdate, useAppVersion } from '../hooks/useAppUpdate';
import { useUpdateSettings } from '../hooks/useUpdateSettings';
import { REPO_URL, formatCheckedAt } from '../utils/appUpdate';
import { useUpdateContent } from './UpdateBanner';

const LICENSE = 'AGPL-3.0';
const PROJECTS_URL = 'https://zoosewu.github.io/apex-code/api/v1/projects.json';
const ALL_PROJECTS_URL = 'https://zoosewu.github.io/apex-code/';
/** apex-code docs/API.md: platform names; values not listed here are left out. */
const PLATFORMS: Record<string, string | Record<'zh-TW' | 'en', string>> = {
  windows: 'Windows',
  macos: 'macOS',
  linux: 'Linux',
  browser: { 'zh-TW': '瀏覽器', en: 'Browser' },
  vscode: 'VS Code',
  docker: 'Docker',
};

export default function AboutSettings() {
  const { t } = useTranslation();
  const version = useAppVersion();
  const settings = useAtomValue(settingsAtom);
  const update = useUpdateSettings();
  const state = useAtomValue(updateStateAtom);
  const { checkNow } = useAppUpdate();
  const busy = state.kind === 'checking' || state.kind === 'downloading' || state.kind === 'ready' || state.kind === 'restarting';

  return (
    <Box>
      <Paper variant="outlined" sx={{ p: 2.5 }}>
        <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 2 }}>
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography variant="h6" component="h2">
              Zoo Downloader{' '}
              <Typography component="span" variant="body1" color="text.secondary">
                {version && `v${version}`}
              </Typography>
            </Typography>
            <Typography variant="body2" color="text.secondary">
              {t('about.tagline')}
            </Typography>
          </Box>
          <Button
            variant="outlined"
            disabled={busy}
            onClick={() => checkNow(true)}
            // The spinner's place is kept, so the button keeps its width while checking.
            startIcon={<Box sx={{ width: 12, height: 12, display: 'flex' }}>{state.kind === 'checking' && <CircularProgress size={12} />}</Box>}
          >
            {t('update.check')}
          </Button>
        </Box>

        <Box sx={{ mt: 2, minHeight: 32, display: 'flex', alignItems: 'center' }}>
          <Status />
        </Box>
        <FormControlLabel
          control={<Checkbox checked={settings.checkAppUpdates} onChange={(e) => update({ checkAppUpdates: e.target.checked })} />}
          label={<Typography variant="body2">{t('update.auto')}</Typography>}
        />

        <Stack direction="row" spacing={1} divider={<Typography color="text.disabled">·</Typography>} sx={{ mt: 1, flexWrap: 'wrap' }}>
          <Link href={`${REPO_URL}/releases`} target="_blank" rel="noreferrer" variant="body2">
            {t('update.notes')}
          </Link>
          <Link href={REPO_URL} target="_blank" rel="noreferrer" variant="body2">
            {t('about.source')}
          </Link>
          <Link href={`${REPO_URL}/issues`} target="_blank" rel="noreferrer" variant="body2">
            {t('about.issues')}
          </Link>
          <Link href={`${REPO_URL}/blob/main/LICENSE`} target="_blank" rel="noreferrer" variant="body2">
            {t('about.license', { license: LICENSE })}
          </Link>
        </Stack>

        <OtherProjects />
      </Paper>
    </Box>
  );
}

/** The update status line. */
function Status() {
  const { t, i18n } = useTranslation();
  const wide = /^(zh|ja)/.test(i18n.language);
  const state = useAtomValue(updateStateAtom);
  const lastCheck = useAtomValue(settingsAtom).updateLastCheck;
  const { checkNow } = useAppUpdate();
  const content = useUpdateContent(state, { withSkip: false });

  if (content) {
    return (
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
        <Typography variant="body2" component="div" color={state.kind === 'failed' ? 'error' : 'text.primary'}>
          {content.message}
        </Typography>
        {content.actions}
      </Box>
    );
  }
  switch (state.kind) {
    case 'checking':
      return <Typography variant="body2">{t('update.checking')}</Typography>;
    case 'checkFailed':
      return (
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Typography variant="body2" color="error">
            {t('update.checkFailed')}
          </Typography>
          <Button size="small" onClick={() => checkNow(true)}>
            {t('update.retry')}
          </Button>
        </Box>
      );
    case 'upToDate':
      return (
        <Typography variant="body2">
          {t('update.latest')}
          {lastCheck && (
            <Typography component="span" variant="body2" color="text.secondary" sx={{ ml: wide ? 0 : 0.5 }}>
              {(wide ? '（' : '(') + t('update.lastChecked', { time: formatCheckedAt(lastCheck, i18n.language) }) + (wide ? '）' : ')')}
            </Typography>
          )}
        </Typography>
      );
    default:
      return null;
  }
}

interface Project {
  id: string;
  name: string;
  tagline?: Record<string, string>;
  platforms?: string[];
  links?: { repo?: string };
  screenshots?: Array<{ src?: Record<string, string> }>;
}

/** The author's other projects, from apex-code's project list; left out when it cannot be read. */
function OtherProjects() {
  const { t, i18n } = useTranslation();
  const [projects, setProjects] = useState<Project[] | null>(null);
  const lang = i18n.language.startsWith('zh') ? 'zh-TW' : 'en';
  const pick = (value?: string | Record<string, string>) => (typeof value === 'string' ? value : (value?.[lang] ?? value?.en ?? ''));
  const platforms = (p: Project) =>
    (Array.isArray(p.platforms) ? p.platforms : [])
      .filter((id) => PLATFORMS[id])
      .map((id) => pick(PLATFORMS[id]))
      .join(' · ');

  useEffect(() => {
    let live = true;
    fetch(PROJECTS_URL)
      .then((res) => (res.ok ? res.json() : Promise.reject(new Error(`HTTP ${res.status}`))))
      .then((data: { projects?: Project[] }) => {
        // Fields and values it does not know are left alone (apex-code docs/API.md).
        const others = (data.projects ?? []).filter((p) => p.id !== 'zoo-downloader' && p.links?.repo);
        if (live) setProjects(others);
      })
      .catch((e) => console.warn('[about] project list:', e instanceof Error ? e.message : e));
    return () => {
      live = false;
    };
  }, []);

  if (!projects?.length) return null;
  return (
    <>
      <Divider sx={{ my: 2.5 }} />
      <Box sx={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 2, mb: 1.5 }}>
        <Typography variant="subtitle2" component="h3">
          {t('about.otherProjects')}
        </Typography>
        <Link href={ALL_PROJECTS_URL} target="_blank" rel="noreferrer" variant="body2">
          {t('about.allProjects')} →
        </Link>
      </Box>
      <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(260px, 1fr))', gap: 1.5 }}>
        {projects.map((p) => {
          const cover = pick(p.screenshots?.[0]?.src);
          const runsOn = platforms(p);
          return (
            <ButtonBase
              key={p.id}
              href={p.links!.repo!}
              target="_blank"
              rel="noreferrer"
              sx={{ justifyContent: 'flex-start', alignItems: 'flex-start', gap: 1.5, p: 0.5, borderRadius: 1, textAlign: 'left', '&:hover': { bgcolor: 'action.hover' } }}
            >
              <Box
                component={cover ? 'img' : 'span'}
                src={cover || undefined}
                alt=""
                loading="lazy"
                sx={{ width: 80, aspectRatio: '16 / 10', flexShrink: 0, borderRadius: 0.5, objectFit: 'cover', bgcolor: 'action.hover' }}
              />
              <Box sx={{ minWidth: 0 }}>
                <Typography variant="body2" sx={{ fontWeight: 600 }}>
                  {p.name}
                </Typography>
                {/* Wraps in full: never cut short with "…" (apex-code docs/API.md). */}
                <Typography variant="caption" component="p" color="text.secondary" sx={{ overflowWrap: 'anywhere' }}>
                  {pick(p.tagline)}
                </Typography>
                {runsOn && (
                  <Typography variant="caption" component="p" color="text.secondary" sx={{ mt: 0.25 }}>
                    {runsOn}
                  </Typography>
                )}
              </Box>
            </ButtonBase>
          );
        })}
      </Box>
    </>
  );
}
