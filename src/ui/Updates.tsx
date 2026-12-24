import { useEffect, useState } from 'react';
import { api, onUpdateProgress, onUpdateStatus } from '../api';
import type { UpdateState } from '../types';
import { Button, Notice, formatDate } from './kit';

export function useUpdateState() {
  const [state, setState] = useState<UpdateState | null>(null);
  useEffect(() => {
    void api.getUpdateStatus().then(setState);
    const unlisten = onUpdateStatus(setState);
    return () => void unlisten.then((stop) => stop());
  }, []);
  return [state, setState] as const;
}

export function Updates({ state, onState }: { state: UpdateState | null; onState: (s: UpdateState) => void }) {
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [received, setReceived] = useState(0);
  const [total, setTotal] = useState<number | null>(null);
  const [verifying, setVerifying] = useState(false);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);
  const release = state?.release;

  useEffect(() => {
    const unlisten = onUpdateProgress((p) => {
      if (p.stage === 'verify') setVerifying(true);
      else {
        setReceived((bytes) => bytes + p.chunk);
        setTotal(p.total);
      }
    });
    return () => void unlisten.then((stop) => stop());
  }, []);

  const check = async () => {
    setChecking(true);
    setMessage(null);
    try {
      onState(await api.checkUpdatesNow(true));
    } catch (e) {
      setMessage({ text: String(e), error: true });
    } finally {
      setChecking(false);
    }
  };

  const install = async () => {
    setInstalling(true);
    setVerifying(false);
    setReceived(0);
    setTotal(null);
    setMessage(null);
    try {
      setMessage({ text: await api.installLatestUpdate(), error: false });
    } catch (e) {
      setMessage({ text: String(e), error: true });
      setInstalling(false);
    }
  };

  const percent = total ? Math.min(100, Math.round((received / total) * 100)) : null;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 overflow-auto px-8 py-6">
        <div className="mx-auto max-w-3xl space-y-4">
          <header className="rounded-xl border border-line bg-panel/60 p-5">
            <h2 className="font-display text-3xl">
              {release
                ? release.name
                : state?.status === 'error'
                  ? 'Vérification impossible'
                  : state
                    ? 'FramePilot est à jour'
                    : 'Vérification…'}
            </h2>
            <p className="mt-1 text-xs text-muted">
              Version installée {state?.current_version ?? '…'}. Dernière vérification :{' '}
              {formatDate(state?.checked_at)}.
            </p>
          </header>
          {state?.message && (
            <Notice tone={state.status === 'error' ? 'bad' : 'warn'}>{state.message}</Notice>
          )}
          {release && (
            <section className="rounded-xl border border-gen/40 bg-panel/60 p-5">
              <p className="mb-2 text-sm text-gen">
                Version {release.version}
                {release.published_at && `, publiée le ${formatDate(release.published_at)}`}
              </p>
              <pre className="selectable m-0 whitespace-pre-wrap font-sans text-sm leading-relaxed">
                {release.body || 'Cette version n’a pas de description.'}
              </pre>
            </section>
          )}
          {message &&
            (message.error ? (
              <Notice tone="bad">{message.text}</Notice>
            ) : (
              <p className="text-sm text-good">{message.text}</p>
            ))}
        </div>
      </div>
      <footer className="flex items-center gap-3 border-t border-line bg-panel px-8 py-3">
        <div className="mr-auto min-w-0 flex-1">
          {installing && (
            <>
              <p className="mb-1 text-xs text-muted">
                {verifying
                  ? 'Vérification de la signature…'
                  : percent === null
                    ? 'Téléchargement…'
                    : `Téléchargement : ${percent} %`}
              </p>
              <div className="h-1.5 max-w-sm rounded bg-raised">
                <div
                  className="h-full rounded bg-real shadow-[0_0_10px_rgb(118_185_0/0.5)]"
                  style={{ width: `${verifying ? 100 : percent ?? 0}%` }}
                />
              </div>
            </>
          )}
        </div>
        <Button disabled={checking || installing} onClick={() => void check()}>
          {checking ? 'Vérification…' : 'Vérifier'}
        </Button>
        <Button variant="primary" disabled={!release || installing} onClick={() => void install()}>
          Installer
        </Button>
      </footer>
    </div>
  );
}