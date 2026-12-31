/**
 * Settings > AI apps: whether AI apps may read WinOrchard, what they see, and the texts that connect one (aiSetup.ts).
 * The reading itself is a program of its own (src-tauri/src/mcp/).
 */
import { useEffect, useRef, useState } from 'preact/hooks';
import { useAiAccess, useSetAiAccess } from '../api/queries';
import type { AiAccess } from '../bindings';
import { Button } from '../components/Button';
import { Switch } from '../components/Switch';
import { t } from '../i18n/language';
import { claudeCodeCommand, instruction, settingsFile } from './aiSetup';
import { Card, Heading } from './Card';

const COPIED_MS = 2000;

const TEXT = {
  get allow() {
    return t('Let AI apps read WinOrchard');
  },
  get shared() {
    return t(
      "They see failed updates and why, and your installed apps. They can't change anything. Most send what they read to their provider.",
    );
  },
  get connect() {
    return t('Connect an AI app');
  },
  get question() {
    return t('Why did my last update in WinOrchard fail?');
  },
  get copy() {
    return t('Copy');
  },
  get copied() {
    return t('Copied');
  },
  get copyFailed() {
    return t("Couldn't copy. Press Ctrl+C.");
  },
};

export function AiApps() {
  const access = useAiAccess();
  const set = useSetAiAccess();
  const error = access.error ?? set.error;

  return (
    <>
      <Heading>{t('AI apps')}</Heading>
      <Card title={TEXT.allow} description={TEXT.shared}>
        <Switch
          label={TEXT.allow}
          checked={access.data?.on ?? false}
          disabled={!access.data}
          change={() => set.mutate(!access.data?.on)}
        />
      </Card>
      {error && (
        <p role="alert" class="text-critical">
          {error.message}
        </p>
      )}
      {access.data?.on && <Connect access={access.data} />}
    </>
  );
}

/** Two steps, so two blocks: connect it one way or another, then ask. */
function Connect({ access }: { access: AiAccess }) {
  return (
    <>
      <section aria-label={TEXT.connect} class="space-y-3 rounded-card border border-line bg-card px-4 py-3">
        <div>
          <h3>{TEXT.connect}</h3>
          <p class="text-xs text-muted">{t('One of these is enough.')}</p>
        </div>
        <CopyRow
          title={t('Instruction')}
          description={t('Paste it into the chat of an AI app that can change its own settings.')}
          text={instruction(access)}
        />
        <CopyRow
          title={t('Claude Code command')}
          description={t('Run it in a terminal.')}
          text={claudeCodeCommand(access)}
        />
        <CopyRow
          title={t('MCP settings')}
          description={t('For the settings file of apps such as Claude Desktop and Cursor.')}
          text={settingsFile(access)}
        />
      </section>
      <div class="rounded-card border border-line bg-card px-4 py-3">
        <CopyRow title={t('Then ask, for example')} description={TEXT.question} text={TEXT.question} />
      </div>
    </>
  );
}

type CopyRowProps = { title: string; description: string; text: string };

function CopyRow({ title, description, text }: CopyRowProps) {
  const [state, setState] = useState<'ready' | 'copied' | 'failed'>('ready');
  const field = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (state === 'failed') field.current?.select();
    if (state !== 'copied') return;
    const timer = setTimeout(() => setState('ready'), COPIED_MS);
    return () => clearTimeout(timer);
  }, [state]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setState('copied');
    } catch {
      setState('failed');
      field.current?.select();
    }
  }

  return (
    // Without `relative`, the hidden status would make the whole window scroll.
    <div class="relative">
      <div class="flex items-center justify-between gap-4">
        <div>
          <p>{title}</p>
          <p class="text-xs text-muted">{description}</p>
        </div>
        <Button label={t('Copy: {0}', title)} minWidth={80} onClick={() => void copy()}>
          {state === 'copied' ? TEXT.copied : TEXT.copy}
        </Button>
        <span role="status" class="sr-only">
          {state === 'copied' && TEXT.copied}
        </span>
      </div>
      {state === 'failed' && (
        <>
          <p role="alert" class="mt-2 text-xs text-caution">
            {TEXT.copyFailed}
          </p>
          <textarea
            ref={field}
            aria-label={title}
            readOnly
            value={text}
            class="mt-1 block h-24 w-full resize-none rounded-control border border-control-line bg-window p-2 font-mono text-xs"
          />
        </>
      )}
    </div>
  );
}
