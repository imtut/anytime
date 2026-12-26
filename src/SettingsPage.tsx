import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import type { SaveStatus } from "./App";
import cornerBottomLeft from "./assets/corner-bottom-left.svg";
import cornerBottomRight from "./assets/corner-bottom-right.svg";
import cornerTopLeft from "./assets/corner-top-left.svg";
import cornerTopRight from "./assets/corner-top-right.svg";
import { ANIMATIONS, CORNERS, PRESETS } from "./presets";
import type { AppSettings, CustomSite, ScreenCorner } from "./types";
import { BrandFooter } from "./WelcomeGuide";

type SettingsTab = "sites" | "interaction";

const MAX_WINDOW_HEIGHT = 591;
const MIN_WINDOW_HEIGHT = 240;

const CORNER_ILLUSTRATIONS: Record<ScreenCorner, string> = {
  "top-left": cornerTopLeft,
  "top-right": cornerTopRight,
  "bottom-left": cornerBottomLeft,
  "bottom-right": cornerBottomRight,
};

const PRESET_BADGES: Record<string, { abbr: string; tone: string }> = {
  dubber: { abbr: "豆", tone: "badge-blue" },
  deepseek: { abbr: "DS", tone: "badge-indigo" },
  qwen: { abbr: "千", tone: "badge-violet" },
  gemini: { abbr: "G", tone: "badge-sky" },
  chatgpt: { abbr: "GP", tone: "badge-emerald" },
};

const QUICK_DELAYS = [150, 300, 500, 800];

function parseHttpUrl(value: string): URL | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return parsed;
    }
    return null;
  } catch {
    return null;
  }
}

function isValidHttpUrl(value: string) {
  return !value.trim() || parseHttpUrl(value) !== null;
}

function formatHost(url: string) {
  const parsed = parseHttpUrl(url);
  return parsed ? parsed.host.replace(/^www\./, "") : url;
}

function faviconCandidates(url: string): string[] {
  const parsed = parseHttpUrl(url);
  if (!parsed) return [];
  return [
    `${parsed.origin}/favicon.ico`,
    `https://www.google.com/s2/favicons?domain=${encodeURIComponent(parsed.hostname)}&sz=64`,
  ];
}

function SiteIcon({
  url,
  fallbackText,
  tone,
}: {
  url: string;
  fallbackText: string;
  tone: string;
}) {
  const candidates = faviconCandidates(url);
  const key = candidates[0] ?? "";
  const [stage, setStage] = useState(0);

  useEffect(() => {
    setStage(0);
  }, [key]);

  const src = candidates[stage];
  if (src) {
    return (
      <span className="site-favicon-wrap" aria-hidden="true">
        <img
          className="site-favicon"
          src={src}
          alt=""
          loading="lazy"
          referrerPolicy="no-referrer"
          onError={() => setStage((current) => current + 1)}
        />
      </span>
    );
  }

  return (
    <span className={`site-badge ${tone}`} aria-hidden="true">
      {fallbackText}
    </span>
  );
}

export function SettingsPage({
  settings,
  saveStatus,
  onChange,
  onOpenWelcome,
}: {
  settings: AppSettings;
  saveStatus: SaveStatus;
  onChange: (partial: Partial<AppSettings>) => void;
  onOpenWelcome: () => void;
}) {
  const [activeTab, setActiveTab] = useState<SettingsTab>("sites");
  const topBarRef = useRef<HTMLDivElement>(null);
  const pageRef = useRef<HTMLElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    let disposed = false;
    let raf = 0;

    const syncWindowHeight = async () => {
      if (disposed || !topBarRef.current || !pageRef.current || !contentRef.current) {
        return;
      }
      const styles = window.getComputedStyle(pageRef.current);
      const padY =
        (parseFloat(styles.paddingTop) || 0) + (parseFloat(styles.paddingBottom) || 0);
      const topBarH = topBarRef.current.getBoundingClientRect().height;
      const contentH = contentRef.current.getBoundingClientRect().height;
      const naturalHeight = Math.ceil(topBarH + contentH + padY + 4);
      const targetHeight = Math.min(
        MAX_WINDOW_HEIGHT,
        Math.max(MIN_WINDOW_HEIGHT, naturalHeight),
      );

      try {
        await invoke("resize_settings", { height: targetHeight });
      } catch {
        try {
          const win = getCurrentWindow();
          const factor = await win.scaleFactor();
          const size = await win.innerSize();
          const currentWidth = Math.round(size.width / factor);
          const currentHeight = Math.round(size.height / factor);
          if (!disposed && Math.abs(currentHeight - targetHeight) >= 2) {
            await win.setSize(new LogicalSize(currentWidth, targetHeight));
          }
        } catch {
          // Browser preview has no Tauri window.
        }
      }
    };

    const scheduleSync = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        void syncWindowHeight();
      });
    };

    scheduleSync();

    const observer = new ResizeObserver(scheduleSync);
    if (contentRef.current) {
      observer.observe(contentRef.current);
    }
    if (topBarRef.current) {
      observer.observe(topBarRef.current);
    }

    return () => {
      disposed = true;
      cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [activeTab, settings.customSites.length]);

  function updateCustom(id: string, patch: Partial<CustomSite>) {
    onChange({
      customSites: settings.customSites.map((site) =>
        site.id === id ? { ...site, ...patch } : site,
      ),
    });
  }

  function addCustom() {
    const site: CustomSite = { id: crypto.randomUUID(), url: "", note: "" };
    onChange({
      customSites: [...settings.customSites, site],
      selectedId: site.id,
    });
  }

  function removeCustom(id: string) {
    const customSites = settings.customSites.filter((site) => site.id !== id);
    onChange({
      customSites,
      selectedId: settings.selectedId === id ? "deepseek" : settings.selectedId,
    });
  }

  const clampedDelay = Math.max(0, Math.min(5000, settings.hoverDelayMs));

  return (
    <>
      <header className="top-bar" ref={topBarRef}>
        <div className="top-spacer" aria-hidden="true" />
        <div className="tab-segment" role="tablist" aria-label="设置分类">
          <button
            type="button"
            role="tab"
            id="tab-sites"
            aria-selected={activeTab === "sites"}
            aria-controls="panel-sites"
            className={`tab-btn ${activeTab === "sites" ? "active" : ""}`}
            onClick={() => setActiveTab("sites")}
          >
            站点设置
          </button>
          <button
            type="button"
            role="tab"
            id="tab-interaction"
            aria-selected={activeTab === "interaction"}
            aria-controls="panel-interaction"
            className={`tab-btn ${activeTab === "interaction" ? "active" : ""}`}
            onClick={() => setActiveTab("interaction")}
          >
            交互设置
          </button>
        </div>
        <div className="top-status">
          <span
            className={`save-badge ${saveStatus !== "idle" ? "visible" : ""}`}
            aria-live="polite"
          >
            <span className="save-dot" aria-hidden="true" />
            {saveStatus === "saving" ? "保存中" : "已保存"}
          </span>
        </div>
      </header>

      <main className="page settings" ref={pageRef}>
        <div className="page-inner" ref={contentRef}>
          {activeTab === "sites" ? (
            <section
              id="panel-sites"
              role="tabpanel"
              aria-labelledby="tab-sites"
              className="group"
            >
              <div className="card site-card" role="radiogroup" aria-label="选择站点">
                {PRESETS.map((preset, index) => {
                  const checked = settings.selectedId === preset.id;
                  const badge = PRESET_BADGES[preset.id] ?? {
                    abbr: preset.name.slice(0, 1),
                    tone: "badge-blue",
                  };
                  return (
                    <label
                      key={preset.id}
                      className={`site-row ${checked ? "selected" : ""} ${
                        index > 0 ? "with-divider" : ""
                      }`}
                    >
                      <input
                        className="sr-radio"
                        type="radio"
                        name="site"
                        value={preset.id}
                        checked={checked}
                        onChange={() => onChange({ selectedId: preset.id })}
                      />
                      <SiteIcon url={preset.url} fallbackText={badge.abbr} tone={badge.tone} />
                      <span className="site-meta">
                        <span className="site-name">{preset.name}</span>
                        <span className="site-url">{formatHost(preset.url)}</span>
                      </span>
                      <span
                        className={`check-mark ${checked ? "checked" : ""}`}
                        aria-hidden="true"
                      >
                        ✓
                      </span>
                    </label>
                  );
                })}

                {settings.customSites.map((site) => {
                  const checked = settings.selectedId === site.id;
                  const valid = isValidHttpUrl(site.url);
                  const fallbackLetter =
                    site.note?.trim().slice(0, 1).toUpperCase() ||
                    formatHost(site.url).slice(0, 1).toUpperCase() ||
                    "#";
                  return (
                    <div
                      key={site.id}
                      className={`site-row custom-row with-divider ${
                        checked ? "selected" : ""
                      }`}
                    >
                      <button
                        type="button"
                        role="radio"
                        aria-checked={checked}
                        aria-label="使用这个自定义网址"
                        className="custom-icon-btn"
                        onClick={() => onChange({ selectedId: site.id })}
                      >
                        <SiteIcon
                          url={site.url}
                          fallbackText={fallbackLetter}
                          tone="badge-slate"
                        />
                      </button>
                      <div className="custom-input-col">
                        <input
                          className="custom-note"
                          type="text"
                          placeholder="备注名称（可选）"
                          value={site.note ?? ""}
                          onFocus={() => {
                            if (!checked) onChange({ selectedId: site.id });
                          }}
                          onChange={(event) =>
                            updateCustom(site.id, { note: event.currentTarget.value })
                          }
                        />
                        <input
                          className={`custom-url ${!valid ? "invalid" : ""}`}
                          type="url"
                          placeholder="https://example.com"
                          value={site.url}
                          onFocus={() => {
                            if (!checked) onChange({ selectedId: site.id });
                          }}
                          onChange={(event) =>
                            updateCustom(site.id, { url: event.currentTarget.value })
                          }
                        />
                        {!valid && (
                          <span className="url-error">
                            请输入以 http:// 或 https:// 开头的网址
                          </span>
                        )}
                      </div>
                      <div className="custom-actions">
                        <button
                          type="button"
                          className="custom-select-btn"
                          aria-label="选中此站点"
                          onClick={() => onChange({ selectedId: site.id })}
                        >
                          <span className={`check-mark ${checked ? "checked" : ""}`}>✓</span>
                        </button>
                        <button
                          type="button"
                          className="icon-remove"
                          aria-label="删除自定义网址"
                          title="删除"
                          onClick={() => removeCustom(site.id)}
                        >
                          ×
                        </button>
                      </div>
                    </div>
                  );
                })}

                <button type="button" className="add-site-row" onClick={addCustom}>
                  <span className="add-plus" aria-hidden="true">
                    +
                  </span>
                  <span>添加自定义网址</span>
                </button>
              </div>
              <p className="panel-footnote">各站点登录状态独立保存在小窗中</p>
            </section>
          ) : (
            <section
              id="panel-interaction"
              role="tabpanel"
              aria-labelledby="tab-interaction"
              className="group"
            >
              <div className="card">
                <div className="block-section">
                  <div className="block-label">触发角落</div>
                  <div className="corner-grid" role="radiogroup" aria-label="触发角">
                    {CORNERS.map((corner) => {
                      const active = settings.corner === corner.id;
                      return (
                        <button
                          key={corner.id}
                          type="button"
                          role="radio"
                          aria-checked={active}
                          aria-label={corner.label}
                          className={`corner-card ${active ? "active" : ""}`}
                          onClick={() => onChange({ corner: corner.id as ScreenCorner })}
                        >
                          <span className="corner-thumb">
                            <img
                              className="corner-svg"
                              src={CORNER_ILLUSTRATIONS[corner.id]}
                              alt=""
                              aria-hidden="true"
                            />
                          </span>
                          <span className="corner-label">{corner.label}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="divider" />

                <div className="block-section delay-block">
                  <div className="delay-top">
                    <span className="row-title">悬停延迟</span>
                    <label className="delay-input-wrap">
                      <input
                        aria-label="悬停延迟（毫秒）"
                        type="number"
                        min={0}
                        max={5000}
                        step={50}
                        value={settings.hoverDelayMs}
                        onChange={(event) => {
                          const next = Number(event.currentTarget.value);
                          onChange({
                            hoverDelayMs: Number.isFinite(next)
                              ? Math.max(0, Math.min(5000, next))
                              : 0,
                          });
                        }}
                      />
                      <span>ms</span>
                    </label>
                  </div>

                  <input
                    aria-label="悬停延迟滑块"
                    className="delay-slider"
                    type="range"
                    min={0}
                    max={1500}
                    step={50}
                    value={Math.min(1500, clampedDelay)}
                    onChange={(event) =>
                      onChange({ hoverDelayMs: Number(event.currentTarget.value) })
                    }
                  />

                  <div className="quick-chips" role="group" aria-label="常用延迟">
                    {QUICK_DELAYS.map((ms) => (
                      <button
                        key={ms}
                        type="button"
                        className={`chip ${settings.hoverDelayMs === ms ? "active" : ""}`}
                        onClick={() => onChange({ hoverDelayMs: ms })}
                      >
                        {ms} ms
                      </button>
                    ))}
                  </div>
                </div>

                <div className="divider" />

                <label className="row-select">
                  <span className="row-title">显隐动画</span>
                  <select
                    aria-label="动画样式"
                    value={settings.animationStyle}
                    onChange={(event) =>
                      onChange({
                        animationStyle: event.currentTarget
                          .value as AppSettings["animationStyle"],
                      })
                    }
                  >
                    {ANIMATIONS.map((style) => (
                      <option key={style.id} value={style.id}>
                        {style.label}
                      </option>
                    ))}
                  </select>
                </label>

                <div className="divider" />

                <label className="row-toggle">
                  <span className="row-toggle-meta">
                    <span className="row-title">启动时显示使用引导</span>
                    <span className="row-sub">每次打开应用时弹出上手引导窗口</span>
                  </span>
                  <span className="switch">
                    <input
                      type="checkbox"
                      checked={settings.showWelcomeOnStartup}
                      onChange={(event) =>
                        onChange({ showWelcomeOnStartup: event.currentTarget.checked })
                      }
                    />
                    <span className="switch-track" aria-hidden="true" />
                  </span>
                </label>
              </div>
            </section>
          )}
          <BrandFooter onOpenGuide={onOpenWelcome} />
        </div>
      </main>
    </>
  );
}
