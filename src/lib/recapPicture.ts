/** The recap summary drawn as a 1080 × 1350 PNG. Covers come in as data addresses, so the canvas is not tainted. */

export interface RecapPicture {
  title: string;
  /** `[number, what it counts]`, at most six. */
  stats: [string, string][];
  topHeading: string;
  top: { title: string; count: string; cover: string | null }[];
  lines: string[];
  rtl: boolean;
  colors: { background: string; card: string; text: string; muted: string; pill: string };
  font: string;
}

const WIDTH = 1080;
const HEIGHT = 1350;
const MARGIN = 72;

function load(src: string | null): Promise<HTMLImageElement | null> {
  if (!src) return Promise.resolve(null);
  return new Promise((resolve) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = src;
  });
}

/** The PNG as base64. */
export async function drawRecapPicture(p: RecapPicture): Promise<string> {
  const canvas = document.createElement('canvas');
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('No canvas');
  const covers = await Promise.all(p.top.map((s) => load(s.cover)));
  context.direction = p.rtl ? 'rtl' : 'ltr';
  context.textAlign = 'start';
  context.textBaseline = 'alphabetic';

  // Everything is placed from the reading start: mirrored right to left.
  const x = (start: number) => (p.rtl ? WIDTH - start : start);
  const box = (start: number, width: number) => (p.rtl ? WIDTH - start - width : start);
  const text = (value: string, start: number, y: number, size: number, color: string, width: number, weight = 400, smallest = size) => {
    let px = size;
    const setFont = () => (context.font = `${weight} ${px}px ${p.font}`);
    setFont();
    while (px > smallest && context.measureText(value).width > width) {
      px -= 1;
      setFont();
    }
    context.fillStyle = color;
    let shown = value;
    while (shown.length > 1 && context.measureText(shown).width > width) shown = `${shown.slice(0, -2).trimEnd()}…`;
    context.fillText(shown, x(start), y);
  };

  context.fillStyle = p.colors.background;
  context.fillRect(0, 0, WIDTH, HEIGHT);
  context.fillStyle = p.colors.pill;
  context.fillRect(0, 0, WIDTH, 18);

  const inner = WIDTH - 2 * MARGIN;
  text(p.title, MARGIN, 140, 76, p.colors.text, inner, 700, 44);

  const cell = (inner - 24) / 2;
  p.stats.forEach(([value, label], i) => {
    const start = MARGIN + (i % 2) * (cell + 24);
    const y = 180 + Math.floor(i / 2) * 140;
    context.fillStyle = p.colors.card;
    context.fillRect(box(start, cell), y, cell, 124);
    text(value, start + 28, y + 68, 54, p.colors.text, cell - 56, 700);
    text(label, start + 28, y + 106, 26, p.colors.muted, cell - 56);
  });

  text(p.topHeading, MARGIN, 648, 34, p.colors.text, inner, 700);
  p.top.forEach((show, i) => {
    const y = 674 + i * 80;
    const cover = covers[i];
    context.fillStyle = p.colors.card;
    context.fillRect(box(MARGIN, 48), y, 48, 70);
    if (cover) context.drawImage(cover, box(MARGIN, 48), y, 48, 70);
    text(show.title, MARGIN + 74, y + 32, 30, p.colors.text, inner - 74, 600);
    text(show.count, MARGIN + 74, y + 63, 24, p.colors.muted, inner - 74);
  });

  p.lines.forEach((line, i) => {
    const last = i === p.lines.length - 1;
    text(line, MARGIN, 1250 + (i - p.lines.length + 1) * 40, last ? 30 : 26, last ? p.colors.text : p.colors.muted, inner, 400, 20);
  });
  text('Anix', MARGIN, HEIGHT - 40, 34, p.colors.pill, inner, 700);

  return canvas.toDataURL('image/png').split(',')[1];
}
