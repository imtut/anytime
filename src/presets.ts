import type { AnimationStyle, AppSettings, ScreenCorner, SitePreset } from "./types";

export const PRESETS: SitePreset[] = [
  { id: "dubber", name: "豆包", url: "https://www.doubao.com" },
  { id: "deepseek", name: "DeepSeek", url: "https://chat.deepseek.com" },
  { id: "qwen", name: "通义千问", url: "https://chat.qwen.ai" },
  { id: "gemini", name: "Gemini", url: "https://gemini.google.com" },
  { id: "chatgpt", name: "ChatGPT", url: "https://chatgpt.com" },
];

export const CORNERS: { id: ScreenCorner; label: string }[] = [
  { id: "top-left", label: "左上" },
  { id: "top-right", label: "右上" },
  { id: "bottom-left", label: "左下" },
  { id: "bottom-right", label: "右下" },
];

export const ANIMATIONS: { id: AnimationStyle; label: string }[] = [
  { id: "fade-slide", label: "淡入滑动" },
  { id: "slide-corner", label: "从角落滑入" },
  { id: "scale-pop", label: "缩放弹出" },
  { id: "fade-scale", label: "淡入缩放" },
  { id: "sheet", label: "顶部落下" },
  { id: "fade", label: "纯淡入淡出" },
  { id: "slide-side", label: "侧边滑入" },
  { id: "slide-vertical", label: "上下抽屉" },
  { id: "corner-bloom", label: "角落绽放" },
  { id: "zoom-in", label: "大幅缩放" },
  { id: "dock-genie", label: "神奇效果" },
  { id: "none", label: "无动画（立即显隐）" },
];

export const BRAND_INFO = {
  lab: "土酱实验室",
  websiteUrl: "https://tut.wang",
} as const;

export const DEFAULT_SETTINGS: AppSettings = {
  corner: "top-right",
  hoverDelayMs: 300,
  animationStyle: "fade-slide",
  selectedId: "deepseek",
  customSites: [],
  showWelcomeOnStartup: true,
};

export function resolveSite(settings: AppSettings): { name: string; url: string } {
  const preset = PRESETS.find((item) => item.id === settings.selectedId);
  if (preset) {
    return { name: preset.name, url: preset.url };
  }
  const custom = settings.customSites.find((item) => item.id === settings.selectedId);
  return { name: custom?.note?.trim() || "自定义网址", url: custom?.url.trim() ?? "" };
}
