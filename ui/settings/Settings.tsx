/**
 * The Settings page: WinOrchard itself first (ProjectCard.tsx), then the app, updating other apps, the Tools tab, and
 * what few people need last.
 */
import { t } from '../i18n/language';
import { getVersion } from '@tauri-apps/api/app';
import { useEffect, useState } from 'preact/hooks';
import { useTopgradeAvailable } from '../api/queries';
import { commands } from '../bindings';
import { Button } from '../components/Button';
import { Switch } from '../components/Switch';
import { AiApps } from './AiApps';
import { Card, Heading } from './Card';
import { Developer, turnOffDeveloperOptions } from './Developer';
import { DEFAULT_PREFERENCES, type Preferences } from './preferences';
import { ProblemReport } from './ProblemReport';
import { ProjectCard } from './ProjectCard';
import type { useAppUpdate } from './useAppUpdate';

const TEXT = {
  get title() {
    return t('Settings');
  },
  get back() {
    return t('Back');
  },
  get appTheme() {
    return t('App theme');
  },
  get windows() {
    return t('Use Windows setting');
  },
  get light() {
    return t('Light');
  },
  get dark() {
    return t('Dark');
  },
  get launch() {
    return t('Check for updates when WinOrchard opens');
  },
  get elevate() {
    return t('One administrator prompt for several apps');
  },
  get unknown() {
    return t('Show apps with an unknown version');
  },
  get system() {
    return t('Show the Tools tab');
  },
  get autoUpdate() {
    return t('Look for new versions of WinOrchard');
  },
  get desktopShortcuts() {
    return t('Desktop');
  },
  get startMenu() {
    return t('Start menu');
  },
  get askShortcuts() {
    return t('Ask for each app');
  },
  get developer() {
    return t('Developer mode');
  },
  get folder() {
    return t('Open');
  },
  get quit() {
    return t('Quit WinOrchard');
  },
  get unskip() {
    return t('Unskip');
  },
  get noSkipped() {
    return t('None');
  },
};

type Props = {
  preferences: Preferences;
  onChange: (value: Preferences) => void;
  onClose: () => void;
  appUpdate: ReturnType<typeof useAppUpdate>;
  onShowNotes: () => void;
  busy: boolean;
};

export function Settings({ preferences, onChange, onClose, onShowNotes, appUpdate, busy }: Props) {
  const topgrade = useTopgradeAvailable(true);
  const [version, setVersion] = useState('');
  const [reporting, setReporting] = useState(false);
  const [folderError, setFolderError] = useState('');

  useEffect(() => {
    void getVersion().then(setVersion);
  }, []);

  function toggle(
    key:
      | 'checkOnLaunch'
      | 'elevateBatches'
      | 'showUnknownVersions'
      | 'showSystemTab'
      | 'checkAppUpdates'
      | 'desktopShortcuts'
      | 'startMenuEntries'
      | 'askShortcuts',
  ) {
    onChange({ ...preferences, [key]: !preferences[key] });
  }

  function toggleDeveloperMode() {
    if (preferences.developerMode) void turnOffDeveloperOptions();
    onChange({ ...preferences, developerMode: !preferences.developerMode });
  }

  async function openFolder() {
    const result = await commands.openDataFolder();
    setFolderError(result.status === 'error' ? result.error : '');
  }

  function unskip(key: string) {
    const skipped = { ...preferences.skipped };
    delete skipped[key];
    onChange({ ...preferences, skipped });
  }

  return (
    <main class="motion-rise-inside flex min-h-0 grow flex-col px-3 pb-3">
      <header class="mb-2 flex items-center gap-2">
        <Button square label={TEXT.back} onClick={onClose}>
          ←
        </Button>
        <h1 class="text-xl font-semibold">{TEXT.title}</h1>
      </header>
      <div class="min-h-0 overflow-y-auto">
        <div class="mx-auto max-w-200 space-y-1 px-1 pb-6">
          <ProjectCard
            version={version}
            appUpdate={appUpdate}
            onShowNotes={onShowNotes}
            onReport={() => setReporting(true)}
          />
          {reporting && <ProblemReport onClose={() => setReporting(false)} />}
          <Card title={TEXT.autoUpdate} description={t('Shows a button in the title bar when there is one.')}>
            <Switch
              label={TEXT.autoUpdate}
              checked={preferences.checkAppUpdates}
              change={() => toggle('checkAppUpdates')}
            />
          </Card>
          <Heading>{t('General')}</Heading>
          <Card title={t('Language')}>
            <select
              aria-label={t('Language')}
              class="min-w-36 rounded-control border border-control-line bg-window px-2 py-1"
              value={preferences.language}
              onChange={(event) => {
                const language = event.currentTarget.value;
                if (language === 'en' || language === 'zh-Hans' || language === 'zh-Hant')
                  onChange({ ...preferences, language });
              }}
            >
              <option value="en" lang="en">
                English
              </option>
              <option value="zh-Hans" lang="zh-Hans">
                简体中文
              </option>
              <option value="zh-Hant" lang="zh-Hant">
                繁體中文
              </option>
            </select>
          </Card>
          <Card title={TEXT.appTheme}>
            <select
              aria-label={TEXT.appTheme}
              class="min-w-36 rounded-control border border-control-line bg-window px-2 py-1"
              value={preferences.theme}
              onChange={(event) => {
                const theme = event.currentTarget.value;
                if (theme === 'system' || theme === 'light' || theme === 'dark') onChange({ ...preferences, theme });
              }}
            >
              <option value="system">{TEXT.windows}</option>
              <option value="light">{TEXT.light}</option>
              <option value="dark">{TEXT.dark}</option>
            </select>
          </Card>
          <Card
            title={t('Keeps running when closed')}
            description={t('Click the icon in the notification area to open it again.')}
          >
            <Button onClick={() => void commands.quitApp()}>{TEXT.quit}</Button>
          </Card>
          <Heading>{t('App updates')}</Heading>
          <Card title={TEXT.launch} description={t('When off, the saved list shows until you refresh.')}>
            <Switch label={TEXT.launch} checked={preferences.checkOnLaunch} change={() => toggle('checkOnLaunch')} />
          </Card>
          <Card title={TEXT.elevate} description={t('Not used for apps installed just for your account.')}>
            <Switch label={TEXT.elevate} checked={preferences.elevateBatches} change={() => toggle('elevateBatches')} />
          </Card>
          <Card title={TEXT.unknown} description={t("Some apps don't report their version.")}>
            <Switch
              label={TEXT.unknown}
              checked={preferences.showUnknownVersions}
              change={() => toggle('showUnknownVersions')}
            />
          </Card>
          <div class="rounded-card border border-line bg-card p-4">
            <p>{t('Skipped updates')}</p>
            <p class="text-xs text-muted">{t('Apps return when a newer version is out.')}</p>
            {Object.keys(preferences.skipped).length === 0 && <p class="mt-2 text-xs text-muted">{TEXT.noSkipped}</p>}
            {Object.entries(preferences.skipped).map(([key, version]) => (
              <div key={key} class="mt-2 flex items-center justify-between gap-4">
                <span>
                  {packageLabel(key)} · {version}
                </span>
                <Button label={t('Unskip {0}', packageLabel(key))} onClick={() => unskip(key)}>
                  {TEXT.unskip}
                </Button>
              </div>
            ))}
          </div>
          {preferences.selfUpdating.length > 0 && (
            <Card
              title={t('Apps that update themselves')}
              description={t('Allow these apps in the update list again.')}
            >
              <Button onClick={() => onChange({ ...preferences, selfUpdating: [] })}>{t('Clear list')}</Button>
            </Card>
          )}
          <Heading note={t('When off, removed after installing. Windows may ask for permission.')}>
            {t('Shortcuts for new apps')}
          </Heading>
          <Card title={TEXT.desktopShortcuts} description={t('Also applies to updates.')}>
            <Switch
              label={t('Desktop shortcuts for new apps')}
              checked={preferences.desktopShortcuts}
              change={() => toggle('desktopShortcuts')}
            />
          </Card>
          <Card
            title={TEXT.startMenu}
            description={t("When off, Windows Search may not find the app. Doesn't affect Microsoft Store apps.")}
          >
            <Switch
              label={t('Start menu shortcuts for new apps')}
              checked={preferences.startMenuEntries}
              change={() => toggle('startMenuEntries')}
            />
          </Card>
          <Card title={TEXT.askShortcuts} description={t('Your choices above are preselected.')}>
            <Switch
              label={TEXT.askShortcuts}
              checked={preferences.askShortcuts}
              change={() => toggle('askShortcuts')}
            />
          </Card>
          <Heading>{t('Tools')}</Heading>
          <Card title={TEXT.system} description={topgradeDescription(topgrade.data)}>
            <Switch label={TEXT.system} checked={preferences.showSystemTab} change={() => toggle('showSystemTab')} />
          </Card>
          <AiApps />
          <Heading>{t('Advanced')}</Heading>
          <Card title={t('Data folder')} description={t('Settings, saved lists and logs.')}>
            <Button label={t('Open data folder')} onClick={openFolder}>
              {TEXT.folder}
            </Button>
          </Card>
          <Card
            title={TEXT.developer}
            description={t('Sample data, simulated runs and the log, for testing WinOrchard.')}
          >
            <Switch
              label={TEXT.developer}
              checked={preferences.developerMode}
              disabled={busy}
              change={toggleDeveloperMode}
            />
          </Card>
          {preferences.developerMode && (
            <Developer busy={busy} resetSettings={() => onChange({ ...DEFAULT_PREFERENCES, developerMode: true })} />
          )}
          {folderError && (
            <p role="alert" class="text-critical">
              {folderError}
            </p>
          )}
        </div>
      </div>
    </main>
  );
}

function packageLabel(key: string): string {
  try {
    return JSON.parse(key)[1] ?? key;
  } catch {
    return key;
  }
}

function topgradeDescription(installed: boolean | undefined): string {
  const about = t('Updates tools such as Scoop, npm, pip, Rust and WSL through Topgrade.');
  if (installed !== false) return about;
  return `${about} ${t('Install it from the Tools tab.')}`;
}
