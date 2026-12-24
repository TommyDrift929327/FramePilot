import { useEffect, useState } from 'react';
import { api } from '../api';
import type { DataPaths, EngineInventory, Settings } from '../types';
import { Button, Notice } from './kit';

export function SettingsPage() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [paths, setPaths] = useState<DataPaths | null>(null);
  const [inventory, setInventory] = useState<EngineInventory | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedPrompt, setCopiedPrompt] = useState(false);

  const fail = (e: unknown) => setError(String(e));
  const scan = () => api.getEngineInventory().then(setInventory).catch(fail);

  useEffect(() => {
    void api.getSettings().then(setSettings).catch(fail);
    void api.getDataPaths().then(setPaths).catch(fail);
    void scan();
  }, []);

  const save = (patch: Partial<Settings>) => {
    if (!settings) return;
    setError(null);
    void api.updateSettings({ ...settings, ...patch }).then(setSettings).catch(fail);
  };

  const copyPrompt = async () => {
    setError(null);
    try {
      const prompt = await api.getOpencodePrompt();
      await navigator.clipboard.writeText(prompt);
      setCopiedPrompt(true);
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="min-h-0 flex-1 overflow-auto px-8 py-6">
      <div className="mx-auto max-w-3xl space-y-6">
        <h2 className="font-display text-3xl">Paramètres</h2>
        {error && <Notice tone="bad">{error}</Notice>}

        {settings && (
          <section className="space-y-3 rounded-xl border border-line bg-panel/60 p-5 text-sm">
            <label className="flex items-center gap-3">
              <input
                type="checkbox"
                className="size-4 accent-real"
                checked={settings.autostart}
                onChange={(e) => save({ autostart: e.target.checked })}
              />
              Lancer FramePilot au démarrage de Windows
            </label>
            <p className="text-xs text-muted">
              Recherche de mises à jour toutes les 5 secondes (fixe).
              Dépôt des mises à jour : {settings.github_repo}
            </p>
          </section>
        )}

        <section className="rounded-xl border border-line bg-panel/60 p-5 text-sm">
          <div className="mb-2 flex items-center justify-between">
            <h3 className="font-display text-lg">Prompt OpenCode de Tim</h3>
            <Button onClick={() => void copyPrompt()}>
              {copiedPrompt ? 'Prompt copié' : 'Coller le prompt'}
            </Button>
          </div>
          <p className="mb-0 text-xs text-muted">
            Copie le prompt exact à donner à l’OpenCode de Tim. Il remplit les dossiers
            persistants <span className="selectable">dll/</span> et{' '}
            <span className="selectable">engines/</span> depuis les sources officielles, sans
            modifier le code ni les fichiers personnels.
          </p>
        </section>

        <section className="rounded-xl border border-line bg-panel/60 p-5 text-sm">
          <div className="mb-2 flex items-center justify-between">
            <h3 className="font-display text-lg">Moteurs et DLL</h3>
            <Button onClick={() => void scan()}>Actualiser</Button>
          </div>
          {paths && (
            <p className="selectable mb-3 break-all text-xs text-muted">Dossier : {paths.root}</p>
          )}
          {inventory?.errors.map((e) => (
            <Notice key={e} tone="bad">
              {e}
            </Notice>
          ))}
          {inventory && !inventory.engines.length && (
            <Notice tone="warn">
              Aucun moteur installé. Place OptiScaler ou DLSS Enabler dans le dossier engines.
            </Notice>
          )}
          <ul className="selectable divide-y divide-line">
            {inventory?.engines.map((engine) => (
              <li key={engine.name} className="flex justify-between gap-4 py-2">
                <span>{engine.name}</span>
                <span className="text-muted">
                  {engine.files.length} fichier{engine.files.length > 1 ? 's' : ''}
                </span>
              </li>
            ))}
            {Object.entries(inventory?.dlls ?? {}).map(([category, files]) => (
              <li key={category} className="flex justify-between gap-4 py-2">
                <span>dll/{category}</span>
                <span className={`truncate ${files.length ? 'text-muted' : 'text-gen'}`}>
                  {files.length
                    ? files.map((f) => f.split('/').pop()).join(', ')
                    : 'vide'}
                </span>
              </li>
            ))}
          </ul>
        </section>
      </div>
    </div>
  );
}