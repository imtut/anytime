import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SettingsPage } from "./SettingsPage";
import { WelcomeGuide } from "./WelcomeGuide";
import { DEFAULT_SETTINGS } from "./presets";
import type { AppSettings } from "./types";
import "./App.css";

export type SaveStatus = "idle" | "saving" | "saved";
type AppView = "welcome" | "settings";

function App() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [view, setView] = useState<AppView>("welcome");
  const [ready, setReady] = useState(false);
  const [saveStatus, setSaveStatus] = useState<SaveStatus>("idle");
  const hydrated = useRef(false);

  useEffect(() => {
    let active = true;
    invoke<AppSettings>("load_settings")
      .then((loaded) => {
        if (active && loaded?.corner && loaded.selectedId) {
          const merged: AppSettings = {
            ...DEFAULT_SETTINGS,
            ...loaded,
            animationStyle: loaded.animationStyle ?? DEFAULT_SETTINGS.animationStyle,
            customSites: loaded.customSites ?? [],
            showWelcomeOnStartup:
              loaded.showWelcomeOnStartup ?? DEFAULT_SETTINGS.showWelcomeOnStartup,
          };
          setSettings(merged);
          setView(merged.showWelcomeOnStartup ? "welcome" : "settings");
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
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    Promise.all([
      listen("open-settings", () => {
        if (!disposed) setView("settings");
      }),
      listen("open-welcome", () => {
        if (!disposed) setView("welcome");
      }),
    ])
      .then((fns) => {
        if (disposed) {
          fns.forEach((fn) => fn());
        } else {
          unlisteners.push(...fns);
        }
      })
      .catch(() => {
        // Browser preview has no Tauri event bus.
      });

    return () => {
      disposed = true;
      unlisteners.forEach((fn) => fn());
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

  async function handleFinishWelcome() {
    try {
      await invoke("save_settings", { settings });
      await invoke("hide_settings");
    } catch {
      setView("settings");
    }
  }

  return (
    <div className="app">
      {view === "welcome" ? (
        <WelcomeGuide
          settings={settings}
          onChange={(partial) => setSettings((current) => ({ ...current, ...partial }))}
          onOpenSettings={() => setView("settings")}
          onFinish={() => void handleFinishWelcome()}
        />
      ) : (
        <SettingsPage
          settings={settings}
          saveStatus={saveStatus}
          onChange={(partial) => setSettings((current) => ({ ...current, ...partial }))}
          onOpenWelcome={() => setView("welcome")}
        />
      )}
    </div>
  );
}

export default App;
