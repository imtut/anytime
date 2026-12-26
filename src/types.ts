export type ScreenCorner =
  | "top-left"
  | "top-right"
  | "bottom-left"
  | "bottom-right";

export type PresetId = "chatgpt" | "gemini" | "deepseek" | "dubber" | "qwen";

export interface SitePreset {
  id: PresetId;
  name: string;
  url: string;
}

export interface CustomSite {
  id: string;
  url: string;
  note?: string;
}

export type AnimationStyle =
  | "fade-slide"
  | "slide-corner"
  | "scale-pop"
  | "fade-scale"
  | "sheet"
  | "fade"
  | "slide-side"
  | "slide-vertical"
  | "corner-bloom"
  | "zoom-in"
  | "dock-genie"
  | "none";

export interface AppSettings {
  corner: ScreenCorner;
  hoverDelayMs: number;
  animationStyle: AnimationStyle;
  selectedId: string;
  customSites: CustomSite[];
  showWelcomeOnStartup: boolean;
}
