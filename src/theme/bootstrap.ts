// Imported first by main.tsx: puts the remembered theme, look (contrast, size, art) and accent on <html> before React renders, so the app does not start in the default theme and
// then change. The stored settings arrive later and have the last word (see useThemeSync).
import { applyLook, applyTheme, storedLook, storedTheme } from './themes';
import { applyZoom, storedZoom } from '../lib/zoomApply';
import { applyAccentOverride, storedAccent } from './accent';

applyTheme(storedTheme());
applyLook(storedLook());
const accent = storedAccent();
if (accent) applyAccentOverride(accent);

// The remembered zoom, applied before React renders so the window does not start at 100 % and jump.
const zoom = storedZoom();
if (zoom !== 100) applyZoom(zoom);
