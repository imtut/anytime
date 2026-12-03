import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { SettingsPage } from "./SettingsPage";
import { DEFAULT_SETTINGS } from "./presets";
import type { AppSettings } from "./types";
import "./App.css";

export type SaveStatus = "idle" | "saving" | "saved";

function App() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [ready, setReady] = useState(false);
  const [saveStatus, setSaveStatus] = useState<SaveStatus>("idle");
  const hydrated = useRef(false);

  useEffect(() => {
    let active = true;
    invoke<AppSettings>("load_settings")
      .then((loaded) => {
        if (active && loaded?.corner && loaded.selectedId) {
          setSettings({
            ...DEFAULT_SETTINGS,
            ...loaded,
            animationStyle: loaded.animationStyle ?? DEFAULT_SETTINGS.animationStyle,
            customSites: loaded.customSites ?? [],
          });
        }
      })
      .catch(() => {
        // Browser preview has no Rust command. Keep the local defaults.
      })
      .finally(() => {
        if (active) {
          setReady(true);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!ready) {
      return;
    }
    if (!hydrated.current) {
      hydrated.current = true;
      return;
    }
    setSaveStatus("saving");
    const timer = window.setTimeout(() => {
      invoke("save_settings", { settings })
        .then(() => {
          setSaveStatus("saved");
        })
        .catch(() => {
          // Browser preview cannot persist.
          setSaveStatus("saved");
        });
    }, 200);
    return () => window.clearTimeout(timer);
  }, [settings, ready]);

  useEffect(() => {
    if (saveStatus !== "saved") {
      return;
    }
    const timer = window.setTimeout(() => setSaveStatus("idle"), 1800);
    return () => window.clearTimeout(timer);
  }, [saveStatus]);

  return (
    <div className="app">
      <SettingsPage
        settings={settings}
        saveStatus={saveStatus}
        onChange={(partial) => setSettings((current) => ({ ...current, ...partial }))}
      />
    </div>
  );
}

export default App;
