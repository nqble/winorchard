/**
 * The window's own title bar, drawn like WinUI's: the logo and app name on the left, the settings gear just left of the
 * window buttons, and minimize, maximize and close at Windows' sizes (46 × 32). The empty space drags the window
 * and a double-click there maximizes it (Tauri's `data-tauri-drag-region`).
 */
import { t } from '../i18n/language';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState } from 'preact/hooks';
import logo from '../../docs/images/logo-small.svg';
import { Glyph, type GlyphName } from '../components/Glyph';
import type { useAppUpdate } from '../settings/useAppUpdate';
import { UpdateButton } from './UpdateButton';

const TEXT = {
  title: 'WinOrchard',
  get settings() {
    return t('Settings');
  },
  get minimize() {
    return t('Minimize');
  },
  get maximize() {
    return t('Maximize');
  },
  get restore() {
    return t('Restore down');
  },
  get close() {
    return t('Close');
  },
};

type Props = {
  onSettings: () => void;
  /** While the release notes are open, the page behind them can't change. */
  settingsDisabled: boolean;
  appUpdate: ReturnType<typeof useAppUpdate>;
};

export function TitleBar({ onSettings, settingsDisabled, appUpdate }: Props) {
  const maximized = useMaximized();
  const appWindow = getCurrentWindow();

  return (
    <header class="flex h-8 shrink-0 items-stretch" data-tauri-drag-region>
      <span class="pointer-events-none flex items-center gap-2 pl-4 text-xs">
        <img src={logo} alt="" class="size-4" />
        {TEXT.title}
      </span>
      <span class="grow" data-tauri-drag-region />
      <UpdateButton update={appUpdate} />
      <CaptionButton
        glyph="settings"
        label={TEXT.settings}
        onClick={onSettings}
        disabled={settingsDisabled}
        glyphSize={16}
      />
      <CaptionButton glyph="minimize" label={TEXT.minimize} onClick={() => appWindow.minimize()} />
      <CaptionButton
        glyph={maximized ? 'restore' : 'maximize'}
        label={maximized ? TEXT.restore : TEXT.maximize}
        onClick={() => appWindow.toggleMaximize()}
      />
      <CaptionButton glyph="close" label={TEXT.close} onClick={() => appWindow.close()} danger />
    </header>
  );
}

type CaptionProps = {
  glyph: GlyphName;
  label: string;
  onClick: () => void;
  danger?: boolean;
  disabled?: boolean;
  glyphSize?: number;
};

function CaptionButton({ glyph, label, onClick, danger, disabled, glyphSize = 10 }: CaptionProps) {
  const hover = danger ? 'enabled:hover:bg-close-hover' : 'enabled:hover:bg-subtle-hover';
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      class={`flex w-[46px] items-center justify-center disabled:opacity-40 ${hover}`}
    >
      <Glyph name={glyph} size={glyphSize} />
    </button>
  );
}

/** Follows the window's maximized state, so the middle button shows maximize or restore. */
function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const appWindow = getCurrentWindow();
    const update = () => appWindow.isMaximized().then(setMaximized);
    update();
    const stop = appWindow.onResized(update);
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }, []);
  return maximized;
}
