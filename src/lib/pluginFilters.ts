import type { PluginInfo, PluginRegions, PluginSubtitles } from '../types';

/**
 * Settings › Plugins filters: language tabs, "Your country", the per-card region line and
 * the subtitle-kind groups. Pure (only `Intl`), so `scripts/plugin-filters-test.mjs` can check it.
 */

type Languages = Pick<PluginInfo, 'sub_languages' | 'dub_languages'>;

/**
 * The languages any plugin serves (sub or dub), one tab each: the user's preferred languages first
 * in their order, then the rest by `nameOf` in `locale`.
 */
export function languageTabs(
  plugins: Languages[],
  preferred: string[],
  nameOf: (code: string) => string,
  locale: string
): string[] {
  const served = new Set(plugins.flatMap((p) => [...(p.sub_languages ?? []), ...(p.dub_languages ?? [])]));
  const first = [...new Set(preferred)].filter((code) => served.has(code));
  const rest = [...served]
    .filter((code) => !first.includes(code))
    .sort((a, b) => nameOf(a).localeCompare(nameOf(b), locale));
  return [...first, ...rest];
}

/** The plugin serves `code` as a sub or a dub; `null` (the All tab) takes every plugin. */
export function servesLanguage(plugin: Languages, code: string | null): boolean {
  return code === null || (plugin.sub_languages ?? []).includes(code) || (plugin.dub_languages ?? []).includes(code);
}

/** Every officially assigned ISO 3166-1 alpha-2 code; the test checks it against the backend's list. */
export const COUNTRY_CODES: readonly string[] = (
  'AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW ' +
  'BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI ' +
  'FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN ' +
  'IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME ' +
  'MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF ' +
  'PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV ' +
  'SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE ' +
  'YT ZA ZM ZW '
).trim().split(' ');

type Where = { regions?: PluginRegions | null; tested_in?: string[] };

/** What a card says for the user's country. `from`: countries it is known to play from, for a VPN. */
export type CountryStatus = { kind: 'vpn'; from: string[] } | { kind: 'plays' } | { kind: 'untested' };

function blocks(regions: PluginRegions | null | undefined, country: string): boolean {
  if (!regions) return false;
  return 'only' in regions ? !regions.only.includes(country) : regions.except.includes(country);
}

export function countryStatus({ regions, tested_in = [] }: Where, country: string): CountryStatus {
  if (blocks(regions, country)) {
    const only = regions && 'only' in regions ? regions.only : [];
    return { kind: 'vpn', from: tested_in.length > 0 ? tested_in.filter((code) => !blocks(regions, code)) : only };
  }
  return { kind: tested_in.includes(country) ? 'plays' : 'untested' };
}

/** Plugins that need a VPN from `country` ('' = not set) after the others, order otherwise kept. */
export function vpnLast<T extends Where>(plugins: T[], country: string): T[] {
  const last = (p: T) => Number(country !== '' && countryStatus(p, country).kind === 'vpn');
  return [...plugins].sort((a, b) => last(a) - last(b));
}

// The project's TS lib (ES2020) predates Intl.ListFormat, which WebKitGTK and Node both have.
const ListFormat = (
  Intl as unknown as { ListFormat: new (locale: string, options: object) => { format(items: string[]): string } }
).ListFormat;

const regionNames = new Map<string, Intl.DisplayNames | null>();

/** A country's name in `locale` ("Germany", "Allemagne"), or the code when it has none. */
export function regionName(code: string, locale: string): string {
  if (!regionNames.has(locale)) {
    let names: Intl.DisplayNames | null = null;
    try {
      names = new Intl.DisplayNames([locale], { type: 'region' });
    } catch {
      // An unknown locale tag: the codes are shown.
    }
    regionNames.set(locale, names);
  }
  return regionNames.get(locale)?.of(code) ?? code;
}

/** The region in the first locale tag that names one ("en-IN", "pt_BR.UTF-8"), upper case; else null. */
export function regionFromLocales(tags: readonly string[]): string | null {
  for (const tag of tags) {
    const region = tag.split(/[-_.@]/).slice(1).find((part) => /^[A-Za-z]{2}$/.test(part));
    if (region) return region.toUpperCase();
  }
  return null;
}

/** Country codes as one list of names in `locale`. */
export function countryList(codes: string[], locale: string): string {
  const names = codes.map((code) => regionName(code, locale));
  return new ListFormat(locale, { type: 'unit', style: 'short' }).format(names);
}

/** What a card says about where the plugin works: the kind and the country names as one list; null when not known. */
export function regionLine(
  regions: PluginRegions | null | undefined,
  locale: string
): { kind: 'only' | 'except'; countries: string } | null {
  if (!regions) return null;
  const kind = 'only' in regions ? 'only' : 'except';
  const codes = 'only' in regions ? regions.only : regions.except;
  if (codes.length === 0) return null;
  return { kind, countries: countryList(codes, locale) };
}

const SUBTITLE_ORDER: (PluginSubtitles | null)[] = ['hard', 'soft', 'both', null];

/** Plugins grouped by subtitle kind (burned-in, soft, both, not known), keeping their order; empty groups left out. */
export function groupBySubtitles<T extends { subtitles?: PluginSubtitles | null }>(
  plugins: T[]
): { kind: PluginSubtitles | null; plugins: T[] }[] {
  return SUBTITLE_ORDER.map((kind) => ({ kind, plugins: plugins.filter((p) => (p.subtitles ?? null) === kind) })).filter(
    (group) => group.plugins.length > 0
  );
}
