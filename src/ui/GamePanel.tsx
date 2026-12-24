import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../api';
import {
  FRAME_GEN_OPTIONS,
  UPSCALING_OPTIONS,
  type CompatibilityReport,
  type GameInfo,
  type OptionStatus,
} from '../types';
import { FrameStrip } from './FrameStrip';
import { Button, Notice, Solution } from './kit';

interface Props {
  game: GameInfo;
  onGamesChanged: () => Promise<void>;
  onNotify: (message: string, error?: boolean) => void;
  onOpenSettings: () => void;
}

const label = (option: string) => (option === 'Disabled' ? 'Désactivé' : option === 'Off' ? 'Aucune' : option);

function Choices({
  title,
  options,
  value,
  statuses,
  onPick,
}: {
  title: string;
  options: readonly string[];
  value: string;
  statuses: Record<string, OptionStatus> | undefined;
  onPick: (option: string) => void;
}) {
  const [inspected, setInspected] = useState<string | null>(null);
  const shownKey = inspected ?? value;
  const shown = statuses?.[shownKey];

  return (
    <section className="rounded-xl border border-line bg-panel/60 p-4">
      <h3 className="mb-3 font-display text-lg">{title}</h3>
      <div className="flex gap-1 rounded-lg bg-night p-1" role="group" aria-label={title}>
        {options.map((option) => {
          const available = statuses?.[option]?.available ?? false;
          const active = option === value;
          return (
            <button
              key={option}
              type="button"
              aria-pressed={active}
              aria-disabled={!available}
              onClick={() => {
                // Locked options stay clickable so the user can read why and the fix.
                if (available) {
                  setInspected(null);
                  onPick(option);
                } else setInspected(option);
              }}
              className={`flex-1 rounded-md py-2.5 font-display text-base transition ${
                active
                  ? 'bg-real text-night shadow-[0_0_16px_rgb(118_185_0/0.35)]'
                  : available
                    ? 'hover:bg-raised'
                    : 'text-muted/50 line-through decoration-muted/40'
              }`}
            >
              {label(option)}
            </button>
          );
        })}
      </div>
      <div className="selectable mt-2 min-h-10 text-xs text-muted">
        {shown && (
          <>
            <p>
              {!shown.available && (
                <strong className="text-ink">{label(shownKey)} indisponible. </strong>
              )}
              {shown.reason}
            </p>
            {shown.missing.length > 0 && <p>Il manque : {shown.missing.join(', ')}</p>}
            {shown.fix && <p className="mt-1 text-ink">{shown.fix}</p>}
          </>
        )}
      </div>
    </section>
  );
}

export function GamePanel({ game, onGamesChanged, onNotify, onOpenSettings }: Props) {
  const [report, setReport] = useState<CompatibilityReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [applyError, setApplyError] = useState<string | null>(null);
  const [upscaling, setUpscaling] = useState(game.applied?.upscaling ?? 'Disabled');
  const [frameGen, setFrameGen] = useState(game.applied?.frame_generation ?? 'Off');
  const [busy, setBusy] = useState(false);
  const request = useRef(0);

  const analyse = useCallback(async () => {
    const id = ++request.current;
    setError(null);
    try {
      const next = await api.getCompatibility(game.id);
      if (id === request.current) setReport(next);
    } catch (e) {
      if (id === request.current) setError(String(e));
    }
  }, [game.id]);

  useEffect(() => {
    void analyse();
  }, [analyse]);

  useEffect(() => {
    setUpscaling(game.applied?.upscaling ?? 'Disabled');
    setFrameGen(game.applied?.frame_generation ?? 'Off');
  }, [game.applied?.applied_at, game.applied?.upscaling, game.applied?.frame_generation]);

  const blocked = game.issues.some((i) => i.includes('Anti-triche'));
  const changed =
    upscaling !== (game.applied?.upscaling ?? 'Disabled') ||
    frameGen !== (game.applied?.frame_generation ?? 'Off');

  const run = async (action: () => Promise<string>): Promise<string | null> => {
    setBusy(true);
    try {
      const ok = await action();
      onNotify(ok);
      return null;
    } catch (e) {
      onNotify(String(e), true);
      return String(e);
    } finally {
      // The backend may have changed files even when it reports an error: always reload.
      await onGamesChanged();
      await analyse();
      setBusy(false);
    }
  };

  const apply = async () => {
    setApplyError(null);
    await run(async () => {
      await api.applyGameSettings(game.id, upscaling, frameGen);
      return `Réglages appliqués à ${game.name}`;
    });
  };

  const restore = () =>
    run(async () => {
      const result = await api.restoreGameFiles(game.id);
      return result.had_backup ? 'Fichiers d’origine restaurés' : 'Aucune sauvegarde à restaurer';
    });

  const removeFolder = () =>
    run(async () => {
      await api.removeGameFolder(game.id);
      return `${game.name} retiré de la bibliothèque`;
    });

  const apiChip = game.api
    ? game.api.includes('confirmé')
      ? 'border-real/40 bg-real/10 text-real'
      : 'border-gen/40 bg-gen/10 text-gen'
    : 'border-line bg-raised text-muted';

  const disabledReason = blocked
    ? 'Jeu protégé par anti-triche : modification refusée'
    : !report
      ? 'Analyse de compatibilité en cours…'
      : !changed
        ? 'Aucun changement sélectionné'
        : upscaling === 'Disabled' && frameGen !== 'Off'
          ? 'La Frame Generation demande un upscaling (DLSS, FSR ou XeSS)'
          : null;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 overflow-auto px-8 py-6">
        <div className="mx-auto max-w-3xl space-y-6">
          <header className="rounded-xl border border-line bg-panel/60 p-5">
            <h2 className="font-display text-3xl">{game.name}</h2>
            <p className="selectable mt-1 break-all text-xs text-muted">{game.path}</p>
            <div className="mt-3 flex flex-wrap gap-2 text-xs">
              <span className="rounded-full border border-line bg-raised px-2.5 py-1 text-muted">
                {game.source}
              </span>
              <span className={`rounded-full border px-2.5 py-1 ${apiChip}`}>
                {game.api ?? 'API graphique non confirmée'}
              </span>
              {report && (
                <span className="rounded-full border border-real/40 bg-real/10 px-2.5 py-1 text-real">
                  {report.gpu.name}
                </span>
              )}
            </div>
          </header>

          {report?.blocker && (
            <Solution
              title="Blocage détecté"
              action={
                <>
                  <Button onClick={onOpenSettings}>Ouvrir les Paramètres</Button>
                  <Button variant="ghost" onClick={() => void analyse()}>
                    Relancer l’analyse
                  </Button>
                </>
              }
            >
              {report.blocker}
            </Solution>
          )}

          {[...new Set([...game.issues, ...(report?.warnings ?? [])])].map((w) => (
            <Notice key={w} tone={w.includes('nti-triche') ? 'bad' : 'warn'}>
              {w}
            </Notice>
          ))}
          {error && (
            <Notice tone="bad">
              Analyse impossible : {error}{' '}
              <button type="button" className="underline" onClick={() => void analyse()}>
                Réessayer
              </button>
            </Notice>
          )}
          {applyError && (
            <Notice tone="bad">
              Application impossible : {applyError}{' '}
              <button type="button" className="underline" onClick={() => void apply()}>
                Réessayer
              </button>
              {game.applied && (
                <>
                  {' · '}
                  <button type="button" className="underline" onClick={() => void restore()}>
                    Restaurer l’original
                  </button>
                </>
              )}
            </Notice>
          )}

          <FrameStrip multiplier={frameGen} />

          {!report && !error ? (
            <p className="text-sm text-muted">Vérification de la compatibilité…</p>
          ) : (
            <>
              <Choices
                title="Upscaling"
                options={UPSCALING_OPTIONS}
                value={upscaling}
                statuses={report?.upscaling}
                onPick={(next) => {
                  setUpscaling(next);
                  if (next === 'Disabled') setFrameGen('Off');
                }}
              />
              <Choices
                title="Frame Generation"
                options={FRAME_GEN_OPTIONS}
                value={frameGen}
                statuses={report?.frame_generation}
                onPick={setFrameGen}
              />
              {upscaling === 'Disabled' && frameGen !== 'Off' && (
                <Notice tone="warn">
                  La Frame Generation demande un upscaling : choisis DLSS, FSR ou XeSS.
                </Notice>
              )}
            </>
          )}
        </div>
      </div>

      <footer className="flex items-center gap-3 border-t border-line bg-panel px-8 py-3">
        <div className="mr-auto min-w-0">
          <p className="flex min-w-0 items-center gap-2 truncate text-sm text-muted">
            <span
              className={`size-2 shrink-0 rounded-full ${
                changed ? 'bg-gen' : game.applied ? 'bg-good' : 'bg-line'
              }`}
              aria-hidden="true"
            />
            {changed
              ? `À appliquer : ${label(upscaling)}, frame gen ${label(frameGen).toLowerCase()}`
              : game.applied
                ? `Actif via ${game.applied.engine}`
                : 'Jeu non modifié'}
          </p>
          {disabledReason && <p className="truncate text-xs text-muted">{disabledReason}</p>}
        </div>
        {game.source === 'Manual' && !game.applied && (
          <Button variant="ghost" disabled={busy} onClick={() => void removeFolder()}>
            Retirer
          </Button>
        )}
        <Button disabled={busy || !game.applied} onClick={() => void restore()}>
          Restaurer l’original
        </Button>
        <Button
          variant="primary"
          disabled={
            busy || blocked || !report || !changed || (upscaling === 'Disabled' && frameGen !== 'Off')
          }
          onClick={() => void apply()}
        >
          {busy ? 'En cours…' : 'Appliquer'}
        </Button>
      </footer>
    </div>
  );
}