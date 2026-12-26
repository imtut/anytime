import { useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import cornerBottomLeft from "./assets/corner-bottom-left.svg";
import cornerBottomRight from "./assets/corner-bottom-right.svg";
import cornerTopLeft from "./assets/corner-top-left.svg";
import cornerTopRight from "./assets/corner-top-right.svg";
import { BRAND_INFO, CORNERS, resolveSite } from "./presets";
import type { AppSettings, ScreenCorner } from "./types";

const MAX_WINDOW_HEIGHT = 591;
const MIN_WINDOW_HEIGHT = 240;

const CORNER_ILLUSTRATIONS: Record<ScreenCorner, string> = {
  "top-left": cornerTopLeft,
  "top-right": cornerTopRight,
  "bottom-left": cornerBottomLeft,
  "bottom-right": cornerBottomRight,
};

export async function openBrandWebsite() {
  try {
    await openUrl(BRAND_INFO.websiteUrl);
  } catch {
    window.open(BRAND_INFO.websiteUrl, "_blank", "noopener,noreferrer");
  }
}

export function BrandFooter({
  onOpenGuide,
}: {
  onOpenGuide?: () => void;
}) {
  return (
    <footer className="brand-footer">
      <span>by</span>
      <button
        type="button"
        className="brand-link"
        onClick={() => void openBrandWebsite()}
        title={BRAND_INFO.websiteUrl}
      >
        {BRAND_INFO.lab}
      </button>
      {onOpenGuide && (
        <>
          <span className="brand-sep" aria-hidden="true">
            ·
          </span>
          <button
            type="button"
            className="brand-link"
            onClick={onOpenGuide}
          >
            使用引导
          </button>
        </>
      )}
    </footer>
  );
}

const STEPS = [
  { id: 0, label: "1. 角落呼出" },
  { id: 1, label: "2. 窗口控制" },
  { id: 2, label: "3. 托盘与设置" },
] as const;

export function WelcomeGuide({
  settings,
  onChange,
  onOpenSettings,
  onFinish,
}: {
  settings: AppSettings;
  onChange: (partial: Partial<AppSettings>) => void;
  onOpenSettings: () => void;
  onFinish: () => void;
}) {
  const [step, setStep] = useState(0);
  const [previewed, setPreviewed] = useState(false);
  const headerRef = useRef<HTMLElement>(null);
  const pageRef = useRef<HTMLElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);

  const cornerLabel =
    CORNERS.find((item) => item.id === settings.corner)?.label ?? "右上";
  const currentSite = resolveSite(settings);

  useLayoutEffect(() => {
    let disposed = false;
    let raf = 0;

    const syncWindowHeight = async () => {
      if (disposed || !headerRef.current || !pageRef.current || !contentRef.current) {
        return;
      }
      const styles = window.getComputedStyle(pageRef.current);
      const padY =
        (parseFloat(styles.paddingTop) || 0) + (parseFloat(styles.paddingBottom) || 0);
      const headerH = headerRef.current.getBoundingClientRect().height;
      const contentH = contentRef.current.getBoundingClientRect().height;
      const naturalHeight = Math.ceil(headerH + contentH + padY + 4);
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
    if (contentRef.current) observer.observe(contentRef.current);
    if (headerRef.current) observer.observe(headerRef.current);

    return () => {
      disposed = true;
      cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [step]);

  async function handlePreview() {
    setPreviewed(true);
    try {
      await invoke("preview_feature");
    } catch {
      // Browser preview has no Tauri window.
    }
  }

  return (
    <>
      <header className="welcome-header" ref={headerRef}>
        <div className="welcome-badge">
          <span className="welcome-dot" aria-hidden="true" />
          <span>已在后台托盘运行</span>
        </div>
        <h1 className="welcome-title">欢迎使用随时问</h1>
        <p className="welcome-subtitle">
          指针停靠屏幕角落即可随时呼出桌面悬浮网页，用完即走
        </p>
      </header>

      <main className="page welcome-page" ref={pageRef}>
        <div className="page-inner welcome-inner" ref={contentRef}>
          <div className="guide-stepper" role="tablist" aria-label="上手引导步骤">
            {STEPS.map((item) => (
              <button
                key={item.id}
                type="button"
                role="tab"
                aria-selected={step === item.id}
                className={`guide-step-tab ${step === item.id ? "active" : ""}`}
                onClick={() => setStep(item.id)}
              >
                {item.label}
              </button>
            ))}
          </div>

          <div className="card guide-card">
            {step === 0 && (
              <div className="guide-body">
                <div className="guide-copy">
                  <div className="guide-heading">把鼠标停在屏幕「{cornerLabel}角」</div>
                  <p className="guide-desc">
                    停留约 <strong>{settings.hoverDelayMs} ms</strong>{" "}
                    后，小窗会从角落滑出，展示你自定义的网页内容（当前为{" "}
                    <strong>{currentSite.name}</strong>，可在设置中自由切换或添加任意网址）。
                  </p>
                </div>

                <div className="corner-grid" role="radiogroup" aria-label="快速选择触发角">
                  {CORNERS.map((corner) => {
                    const active = settings.corner === corner.id;
                    return (
                      <button
                        key={corner.id}
                        type="button"
                        role="radio"
                        aria-checked={active}
                        className={`corner-card ${active ? "active" : ""}`}
                        onClick={() => onChange({ corner: corner.id })}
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

                <div className="guide-try-row">
                  <button
                    type="button"
                    className="btn-try"
                    onClick={() => void handlePreview()}
                  >
                    {previewed ? "再次呼出悬浮窗预览" : "立即呼出小窗试一试"}
                  </button>
                  <span className="guide-try-hint">移开鼠标 0.7s 后自动收起</span>
                </div>
              </div>
            )}

            {step === 1 && (
              <div className="guide-body">
                <div className="guide-copy">
                  <div className="guide-heading">顶部原生标题栏快捷控制</div>
                  <p className="guide-desc">
                    悬浮窗右上角内置常用操作按钮，拖动标题栏空白处可自由调整位置：
                  </p>
                </div>

                <ul className="guide-feature-list">
                  <li className="guide-feature-item">
                    <span className="guide-key">← / →</span>
                    <div className="guide-feature-text">
                      <strong>后退 / 前进</strong>
                      <span>在网页历史记录间快速切换，自动同步可用状态</span>
                    </div>
                  </li>
                  <li className="guide-feature-item">
                    <span className="guide-key">固定</span>
                    <div className="guide-feature-text">
                      <strong>图钉固定（Pin）</strong>
                      <span>开启后移开鼠标不会自动隐藏，方便对照查资料</span>
                    </div>
                  </li>
                  <li className="guide-feature-item">
                    <span className="guide-key">×</span>
                    <div className="guide-feature-text">
                      <strong>关闭收起</strong>
                      <span>取消固定并隐藏小窗，登录状态会自动保留</span>
                    </div>
                  </li>
                </ul>
              </div>
            )}

            {step === 2 && (
              <div className="guide-body">
                <div className="guide-copy">
                  <div className="guide-heading">常驻系统托盘，随时修改配置</div>
                  <p className="guide-desc">
                    关闭本窗口后软件不会退出，而是安静地待在系统托盘里：
                  </p>
                </div>

                <ul className="guide-feature-list">
                  <li className="guide-feature-item">
                    <span className="guide-key">左键</span>
                    <div className="guide-feature-text">
                      <strong>点击托盘图标</strong>
                      <span>不靠角落也能直接呼出悬浮窗</span>
                    </div>
                  </li>
                  <li className="guide-feature-item">
                    <span className="guide-key">右键</span>
                    <div className="guide-feature-text">
                      <strong>打开设置 / 使用引导</strong>
                      <span>切换预设 AI 站点、添加任意自定义网址或调整动画</span>
                    </div>
                  </li>
                </ul>

                <div className="guide-tip-box">
                  提示：随时可在托盘菜单或设置页底部重新打开本引导。
                </div>
              </div>
            )}

            <div className="guide-card-footer">
              <div className="guide-dots" aria-hidden="true">
                {STEPS.map((item) => (
                  <span
                    key={item.id}
                    className={`guide-dot ${step === item.id ? "active" : ""}`}
                  />
                ))}
              </div>
              <div className="guide-nav-btns">
                {step > 0 && (
                  <button
                    type="button"
                    className="btn-link-muted"
                    onClick={() => setStep((current) => current - 1)}
                  >
                    上一步
                  </button>
                )}
                {step < STEPS.length - 1 ? (
                  <button
                    type="button"
                    className="btn-link-accent"
                    onClick={() => setStep((current) => current + 1)}
                  >
                    下一步 →
                  </button>
                ) : (
                  <button
                    type="button"
                    className="btn-link-accent"
                    onClick={onOpenSettings}
                  >
                    前往详细设置 →
                  </button>
                )}
              </div>
            </div>
          </div>

          <div className="welcome-actions">
            <button
              type="button"
              className="btn-secondary"
              onClick={onOpenSettings}
            >
              打开设置
            </button>
            <button
              type="button"
              className="btn-primary"
              onClick={onFinish}
            >
              开始使用
            </button>
          </div>

          <label className="welcome-dismiss-row">
            <input
              type="checkbox"
              checked={!settings.showWelcomeOnStartup}
              onChange={(event) =>
                onChange({ showWelcomeOnStartup: !event.currentTarget.checked })
              }
            />
            <span>下次启动时不再显示此引导窗口</span>
          </label>

          <BrandFooter />
        </div>
      </main>
    </>
  );
}
