const SHADES = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];
const HUES = {
  slate: 'f8fafc f1f5f9 e2e8f0 cbd5e1 94a3b8 64748b 475569 334155 1e293b 0f172a 020617', gray: 'f9fafb f3f4f6 e5e7eb d1d5db 9ca3af 6b7280 4b5563 374151 1f2937 111827 030712',
  zinc: 'fafafa f4f4f5 e4e4e7 d4d4d8 a1a1aa 71717a 52525b 3f3f46 27272a 18181b 09090b', neutral: 'fafafa f5f5f5 e5e5e5 d4d4d4 a3a3a3 737373 525252 404040 262626 171717 0a0a0a',
  stone: 'fafaf9 f5f5f4 e7e5e4 d6d3d1 a8a29e 78716c 57534e 44403c 292524 1c1917 0c0a09', red: 'fef2f2 fee2e2 fecaca fca5a5 f87171 ef4444 dc2626 b91c1c 991b1b 7f1d1d 450a0a',
  orange: 'fff7ed ffedd5 fed7aa fdba74 fb923c f97316 ea580c c2410c 9a3412 7c2d12 431407', amber: 'fffbeb fef3c7 fde68a fcd34d fbbf24 f59e0b d97706 b45309 92400e 78350f 451a03',
  yellow: 'fefce8 fef9c3 fef08a fde047 facc15 eab308 ca8a04 a16207 854d0e 713f12 422006', lime: 'f7fee7 ecfccb d9f99d bef264 a3e635 84cc16 65a30d 4d7c0f 3f6212 365314 1a2e05',
  green: 'f0fdf4 dcfce7 bbf7d0 86efac 4ade80 22c55e 16a34a 15803d 166534 14532d 052e16', emerald: 'ecfdf5 d1fae5 a7f3d0 6ee7b7 34d399 10b981 059669 047857 065f46 064e3b 022c22',
  teal: 'f0fdfa ccfbf1 99f6e4 5eead4 2dd4bf 14b8a6 0d9488 0f766e 115e59 134e4a 042f2e', cyan: 'ecfeff cffafe a5f3fc 67e8f9 22d3ee 06b6d4 0891b2 0e7490 155e75 164e63 083344',
  sky: 'f0f9ff e0f2fe bae6fd 7dd3fc 38bdf8 0ea5e9 0284c7 0369a1 075985 0c4a6e 082f49', blue: 'eff6ff dbeafe bfdbfe 93c5fd 60a5fa 3b82f6 2563eb 1d4ed8 1e40af 1e3a8a 172554',
  indigo: 'eef2ff e0e7ff c7d2fe a5b4fc 818cf8 6366f1 4f46e5 4338ca 3730a3 312e81 1e1b4b', violet: 'f5f3ff ede9fe ddd6fe c4b5fd a78bfa 8b5cf6 7c3aed 6d28d9 5b21b6 4c1d95 2e1065',
  purple: 'faf5ff f3e8ff e9d5ff d8b4fe c084fc a855f7 9333ea 7e22ce 6b21a8 581c87 3b0764', fuchsia: 'fdf4ff fae8ff f5d0fe f0abfc e879f9 d946ef c026d3 a21caf 86198f 701a75 4a044e',
  pink: 'fdf2f8 fce7f3 fbcfe8 f9a8d4 f472b6 ec4899 db2777 be185d 9d174d 831843 500724', rose: 'fff1f2 ffe4e6 fecdd3 fda4af fb7185 f43f5e e11d48 be123c 9f1239 881337 4c0519',
};
const COLOURS = new Map(Object.entries(HUES).flatMap(([name, list]) => list.split(' ').map((hex, at) => [`${name}-${SHADES[at]}`, '#' + hex])));
for (const [name, value] of [['white', '#ffffff'], ['black', '#000000'], ['transparent', 'transparent'], ['current', 'currentColor'], ['inherit', 'inherit']]) COLOURS.set(name, value);

const FIXED = {
  block: 'display:block', 'inline-block': 'display:inline-block', inline: 'display:inline', flex: 'display:flex', 'inline-flex': 'display:inline-flex', grid: 'display:grid', 'inline-grid': 'display:inline-grid', hidden: 'display:none', contents: 'display:contents', table: 'display:table', 'flow-root': 'display:flow-root',
  static: 'position:static', fixed: 'position:fixed', absolute: 'position:absolute', relative: 'position:relative', sticky: 'position:sticky', visible: 'visibility:visible', invisible: 'visibility:hidden', isolate: 'isolation:isolate',
  'flex-row': 'flex-direction:row', 'flex-row-reverse': 'flex-direction:row-reverse', 'flex-col': 'flex-direction:column', 'flex-col-reverse': 'flex-direction:column-reverse', 'flex-wrap': 'flex-wrap:wrap', 'flex-nowrap': 'flex-wrap:nowrap', 'flex-wrap-reverse': 'flex-wrap:wrap-reverse',
  'flex-1': 'flex:1 1 0%', 'flex-auto': 'flex:1 1 auto', 'flex-initial': 'flex:0 1 auto', 'flex-none': 'flex:none', grow: 'flex-grow:1', 'flex-grow': 'flex-grow:1', shrink: 'flex-shrink:1', 'flex-shrink': 'flex-shrink:1',
  'items-start': 'align-items:flex-start', 'items-end': 'align-items:flex-end', 'items-center': 'align-items:center', 'items-baseline': 'align-items:baseline', 'items-stretch': 'align-items:stretch',
  'self-auto': 'align-self:auto', 'self-start': 'align-self:flex-start', 'self-end': 'align-self:flex-end', 'self-center': 'align-self:center', 'self-stretch': 'align-self:stretch',
  'justify-start': 'justify-content:flex-start', 'justify-end': 'justify-content:flex-end', 'justify-center': 'justify-content:center', 'justify-between': 'justify-content:space-between', 'justify-around': 'justify-content:space-around', 'justify-evenly': 'justify-content:space-evenly', 'justify-items-center': 'justify-items:center', 'justify-self-end': 'justify-self:end', 'justify-self-center': 'justify-self:center', 'justify-self-start': 'justify-self:start',
  'content-center': 'align-content:center', 'content-start': 'align-content:flex-start', 'content-end': 'align-content:flex-end', 'content-between': 'align-content:space-between', 'place-items-center': 'place-items:center', 'place-content-center': 'place-content:center', 'place-self-center': 'place-self:center',
  'text-left': 'text-align:left', 'text-center': 'text-align:center', 'text-right': 'text-align:right', 'text-justify': 'text-align:justify', uppercase: 'text-transform:uppercase', lowercase: 'text-transform:lowercase', capitalize: 'text-transform:capitalize', 'normal-case': 'text-transform:none', italic: 'font-style:italic', 'not-italic': 'font-style:normal',
  underline: 'text-decoration-line:underline', 'line-through': 'text-decoration-line:line-through', 'no-underline': 'text-decoration-line:none', truncate: 'overflow:hidden;text-overflow:ellipsis;white-space:nowrap', 'text-ellipsis': 'text-overflow:ellipsis', 'text-balance': 'text-wrap:balance', 'text-pretty': 'text-wrap:pretty', 'text-nowrap': 'text-wrap:nowrap',
  'whitespace-normal': 'white-space:normal', 'whitespace-nowrap': 'white-space:nowrap', 'whitespace-pre': 'white-space:pre', 'whitespace-pre-line': 'white-space:pre-line', 'whitespace-pre-wrap': 'white-space:pre-wrap', 'break-words': 'overflow-wrap:break-word', 'break-all': 'word-break:break-all', 'break-normal': 'overflow-wrap:normal;word-break:normal', 'tabular-nums': 'font-variant-numeric:tabular-nums', antialiased: '-webkit-font-smoothing:antialiased',
  'font-sans': 'font-family:ui-sans-serif,system-ui,sans-serif', 'font-serif': 'font-family:ui-serif,Georgia,serif', 'font-mono': 'font-family:ui-monospace,Menlo,Consolas,monospace', 'align-middle': 'vertical-align:middle', 'align-top': 'vertical-align:top', 'align-bottom': 'vertical-align:bottom', 'align-baseline': 'vertical-align:baseline',
  'pointer-events-none': 'pointer-events:none', 'pointer-events-auto': 'pointer-events:auto', 'select-none': 'user-select:none;-webkit-user-select:none', 'select-text': 'user-select:text;-webkit-user-select:text', 'select-all': 'user-select:all;-webkit-user-select:all', 'resize-none': 'resize:none', 'touch-none': 'touch-action:none', 'appearance-none': 'appearance:none', 'outline-none': 'outline:2px solid transparent;outline-offset:2px',
  'object-cover': 'object-fit:cover', 'object-contain': 'object-fit:contain', 'object-fill': 'object-fit:fill', 'object-center': 'object-position:center', 'bg-cover': 'background-size:cover', 'bg-contain': 'background-size:contain', 'bg-center': 'background-position:center', 'bg-no-repeat': 'background-repeat:no-repeat', 'bg-clip-text': '-webkit-background-clip:text;background-clip:text', 'box-border': 'box-sizing:border-box', 'box-content': 'box-sizing:content-box',
  'border-solid': 'border-style:solid', 'border-dashed': 'border-style:dashed', 'border-dotted': 'border-style:dotted', 'border-double': 'border-style:double', 'border-none': 'border-style:none', 'border-collapse': 'border-collapse:collapse', 'list-none': 'list-style-type:none', 'list-disc': 'list-style-type:disc', 'list-decimal': 'list-style-type:decimal', 'list-inside': 'list-style-position:inside',
  'sr-only': 'position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border-width:0', 'animate-none': 'animation:none', 'animate-spin': 'animation:spin 1s linear infinite', 'animate-ping': 'animation:ping 1s cubic-bezier(0,0,.2,1) infinite', 'animate-pulse': 'animation:pulse 2s cubic-bezier(.4,0,.6,1) infinite', 'animate-bounce': 'animation:bounce 1s infinite',
  'transition-none': 'transition-property:none', 'ease-linear': 'transition-timing-function:linear', 'ease-in': 'transition-timing-function:cubic-bezier(.4,0,1,1)', 'ease-out': 'transition-timing-function:cubic-bezier(0,0,.2,1)', 'ease-in-out': 'transition-timing-function:cubic-bezier(.4,0,.2,1)', 'origin-center': 'transform-origin:center', 'origin-top': 'transform-origin:top', 'origin-bottom': 'transform-origin:bottom', 'origin-left': 'transform-origin:left', 'origin-right': 'transform-origin:right',
  'mix-blend-multiply': 'mix-blend-mode:multiply', 'mix-blend-screen': 'mix-blend-mode:screen', 'mix-blend-overlay': 'mix-blend-mode:overlay', grayscale: '--tf:grayscale(100%);filter:var(--tf)', transform: '',
};
const EASE = ';transition-timing-function:cubic-bezier(.4,0,.2,1);transition-duration:150ms';
for (const [name, of] of [['transition', 'color,background-color,border-color,text-decoration-color,fill,stroke,opacity,box-shadow,transform,translate,scale,rotate,filter,backdrop-filter'], ['transition-all', 'all'], ['transition-colors', 'color,background-color,border-color,text-decoration-color,fill,stroke'], ['transition-opacity', 'opacity'], ['transition-transform', 'transform,translate,scale,rotate'], ['transition-shadow', 'box-shadow']]) FIXED[name] = 'transition-property:' + of + EASE;

const TEXT = { xs: [0.75, 1], sm: [0.875, 1.25], base: [1, 1.5], lg: [1.125, 1.75], xl: [1.25, 1.75], '2xl': [1.5, 2], '3xl': [1.875, 2.25], '4xl': [2.25, 2.5], '5xl': [3, 0], '6xl': [3.75, 0], '7xl': [4.5, 0], '8xl': [6, 0], '9xl': [8, 0] };
const WEIGHT = { thin: 100, extralight: 200, light: 300, normal: 400, medium: 500, semibold: 600, bold: 700, extrabold: 800, black: 900 };
const ROUND = { none: '0', sm: '.125rem', '': '.25rem', md: '.375rem', lg: '.5rem', xl: '.75rem', '2xl': '1rem', '3xl': '1.5rem', full: '9999px' };
const SHADOW = { sm: '0 1px 2px 0 rgb(0 0 0/.05)', '': '0 1px 3px 0 rgb(0 0 0/.1),0 1px 2px -1px rgb(0 0 0/.1)', md: '0 4px 6px -1px rgb(0 0 0/.1),0 2px 4px -2px rgb(0 0 0/.1)', lg: '0 10px 15px -3px rgb(0 0 0/.1),0 4px 6px -4px rgb(0 0 0/.1)', xl: '0 20px 25px -5px rgb(0 0 0/.1),0 8px 10px -6px rgb(0 0 0/.1)', '2xl': '0 25px 50px -12px rgb(0 0 0/.25)', inner: 'inset 0 2px 4px 0 rgb(0 0 0/.05)', none: '0 0 #0000' };
const BLUR = { none: '0', sm: '4px', '': '8px', md: '12px', lg: '16px', xl: '24px', '2xl': '40px', '3xl': '64px' };
const MOST = { xs: '20rem', sm: '24rem', md: '28rem', lg: '32rem', xl: '36rem', '2xl': '42rem', '3xl': '48rem', '4xl': '56rem', '5xl': '64rem', '6xl': '72rem', '7xl': '80rem', none: 'none', prose: '65ch' };
const TRACK = { tighter: '-.05em', tight: '-.025em', normal: '0', wide: '.025em', wider: '.05em', widest: '.1em' };
const LEAD = { none: '1', tight: '1.25', snug: '1.375', normal: '1.5', relaxed: '1.625', loose: '2' };
const SIDES = { p: ['padding'], px: ['padding-left', 'padding-right'], py: ['padding-top', 'padding-bottom'], pt: ['padding-top'], pr: ['padding-right'], pb: ['padding-bottom'], pl: ['padding-left'], m: ['margin'], mx: ['margin-left', 'margin-right'], my: ['margin-top', 'margin-bottom'], mt: ['margin-top'], mr: ['margin-right'], mb: ['margin-bottom'], ml: ['margin-left'], gap: ['gap'], 'gap-x': ['column-gap'], 'gap-y': ['row-gap'], inset: ['inset'], 'inset-x': ['left', 'right'], 'inset-y': ['top', 'bottom'], top: ['top'], right: ['right'], bottom: ['bottom'], left: ['left'], w: ['width'], h: ['height'], size: ['width', 'height'], 'min-w': ['min-width'], 'min-h': ['min-height'], 'max-w': ['max-width'], 'max-h': ['max-height'], basis: ['flex-basis'], indent: ['text-indent'] };
const CORNERS = { t: ['top-left', 'top-right'], b: ['bottom-left', 'bottom-right'], l: ['top-left', 'bottom-left'], r: ['top-right', 'bottom-right'], tl: ['top-left'], tr: ['top-right'], bl: ['bottom-left'], br: ['bottom-right'] };
const EDGES = { t: ['top'], b: ['bottom'], l: ['left'], r: ['right'], x: ['left', 'right'], y: ['top', 'bottom'] };
const WAYS = { t: 'to top', tr: 'to top right', r: 'to right', br: 'to bottom right', b: 'to bottom', bl: 'to bottom left', l: 'to left', tl: 'to top left' };
const VARIANTS = { hover: ':hover', focus: ':focus', active: ':active', disabled: ':disabled', 'focus-visible': ':focus-visible', 'focus-within': ':focus-within', first: ':first-child', last: ':last-child', odd: ':nth-child(odd)', even: ':nth-child(even)', checked: ':checked', placeholder: '::placeholder', before: '::before', after: '::after' };
const WIDTHS = { sm: 640, md: 768, lg: 1024, xl: 1280, '2xl': 1536 };

const own = (said) => { const its = /^\[(.+)\]$/.exec(said); return its === null ? null : its[1].replace(/\\_/g, '\u0000').replace(/_/g, ' ').replace(/\u0000/g, '_').replace(/^(length|color|number|percentage):/, ''); };
function lengthOf(said, prop) {
  const its = own(said);
  if (its !== null) return its;
  if (said === 'px') return '1px';
  if (said === 'full') return '100%';
  if (said === 'auto') return 'auto';
  if (said === 'screen') return /height|top|bottom/.test(prop) ? '100vh' : '100vw';
  if (said === 'svh' || said === 'dvh' || said === 'dvw' || said === 'svw') return '100' + said;
  if (said === 'min' || said === 'max' || said === 'fit') return said + '-content';
  if (/^max-(width)$/.test(prop) && MOST[said]) return MOST[said];
  const part = /^(\d+)\/(\d+)$/.exec(said);
  if (part) return (100 * part[1]) / part[2] + '%';
  return /^\d+(\.\d+)?$/.test(said) ? said / 4 + 'rem' : null;
}
function colourOf(said) {
  const cut = /^(.*?)(?:\/(\d+|\[[^\]]+\]))?$/.exec(said), name = cut[1], value = own(name) ?? COLOURS.get(name);
  if (value === undefined || (own(name) !== null && !/^(#|rgb|hsl|oklch|oklab|lab|lch|var|color|[a-z]+$)/.test(value))) return null;
  if (cut[2] === undefined) return value;
  const share = own(cut[2]) ?? cut[2] / 100;
  return `color-mix(in srgb, ${value} ${Number(share) * 100}%, transparent)`;
}
const lines = (props, value) => (value === null ? null : props.map((prop) => `${prop}:${value}`).join(';'));
const numbered = (said) => own(said) ?? (/^\d+(\.\d+)?$/.test(said) ? said : null);

function bodyOf(name) {
  if (FIXED[name] !== undefined) return FIXED[name];
  const minus = name.startsWith('-'), said = minus ? name.slice(1) : name;
  const any = /^\[([a-z-]+):(.+)\]$/.exec(said);
  if (any) return any[1] + ':' + any[2].replace(/_/g, ' ');
  const sided = /^(p[xytrbl]?|m[xytrbl]?|gap(?:-[xy])?|inset(?:-[xy])?|top|right|bottom|left|(?:min-|max-)?[wh]|size|basis|indent)-(.+)$/.exec(said);
  if (sided) { const value = lengthOf(sided[2], SIDES[sided[1]][0]); return value === null ? null : lines(SIDES[sided[1]], minus ? `calc(${value} * -1)` : value); }
  const at = said.indexOf('-'), head = at < 0 ? said : said.slice(0, at), rest = at < 0 ? '' : said.slice(at + 1);
  const sign = minus ? '-' : '';
  switch (head) {
    case 'text': {
      const size = TEXT[rest.split('/')[0]];
      if (size) return `font-size:${size[0]}rem;line-height:${size[1] === 0 ? 1 : size[1] + 'rem'}`;
      const colour = colourOf(rest);
      return colour !== null ? 'color:' + colour : own(rest) === null ? null : 'font-size:' + own(rest);
    }
    case 'bg': {
      const way = /^gradient-to-([a-z]+)$/.exec(rest) ?? /^linear-to-([a-z]+)$/.exec(rest);
      if (way && WAYS[way[1]]) return `background-image:linear-gradient(${WAYS[way[1]]},var(--tf-from,transparent),var(--tf-via,)var(--tf-to,transparent))`;
      if (/^\[(url|linear-gradient|radial-gradient)/.test(rest)) return 'background-image:' + own(rest);
      const colour = colourOf(rest);
      return colour === null ? null : 'background-color:' + colour;
    }
    case 'from': case 'to': { const colour = colourOf(rest); return colour === null ? null : `--tf-${head}:${colour}`; }
    case 'via': { const colour = colourOf(rest); return colour === null ? null : `--tf-via:${colour},`; }
    case 'font': return WEIGHT[rest] ? 'font-weight:' + WEIGHT[rest] : own(rest) === null ? null : /^\d+$/.test(own(rest)) ? 'font-weight:' + own(rest) : 'font-family:' + own(rest);
    case 'leading': return LEAD[rest] ? 'line-height:' + LEAD[rest] : lines(['line-height'], lengthOf(rest, ''));
    case 'tracking': return TRACK[rest] ? 'letter-spacing:' + TRACK[rest] : lines(['letter-spacing'], own(rest));
    case 'rounded': {
      if (ROUND[rest] !== undefined || own(rest) !== null) return 'border-radius:' + (own(rest) ?? ROUND[rest]);
      const cut = /^(tl|tr|bl|br|t|b|l|r)(?:-(.+))?$/.exec(rest), value = cut && (own(cut[2] ?? '') ?? ROUND[cut[2] ?? '']);
      return value ? CORNERS[cut[1]].map((corner) => `border-${corner}-radius:${value}`).join(';') : null;
    }
    case 'border': {
      const cut = /^([tblrxy])(?:-(.+))?$/.exec(rest), edges = cut ? EDGES[cut[1]].map((edge) => 'border-' + edge) : ['border'], more = cut ? cut[2] ?? '' : rest;
      if (more === '' || /^\d+$/.test(more)) return lines(edges.map((edge) => edge + '-width'), (more === '' ? 1 : more) + 'px');
      const colour = colourOf(more);
      return colour !== null ? lines(edges.map((edge) => edge + '-color'), colour) : lines(edges.map((edge) => edge + '-width'), own(more));
    }
    case 'shadow': return SHADOW[rest] ? 'box-shadow:' + SHADOW[rest] : own(rest) === null ? null : 'box-shadow:' + own(rest);
    case 'ring': {
      if (rest === '' || /^\d+$/.test(rest)) return `box-shadow:0 0 0 ${rest === '' ? 3 : rest}px var(--tf-ring,rgb(59 130 246/.5))`;
      const colour = colourOf(rest);
      return colour === null ? null : '--tf-ring:' + colour;
    }
    case 'opacity': return own(rest) !== null ? 'opacity:' + own(rest) : numbered(rest) === null ? null : 'opacity:' + rest / 100;
    case 'z': return rest === 'auto' ? 'z-index:auto' : numbered(rest) === null ? null : `z-index:${sign}${numbered(rest)}`;
    case 'order': return rest === 'first' ? 'order:-9999' : rest === 'last' ? 'order:9999' : numbered(rest) === null ? null : `order:${sign}${numbered(rest)}`;
    case 'grow': case 'shrink': return numbered(rest) === null ? null : `flex-${head}:${numbered(rest)}`;
    case 'flex': return own(rest) === null ? null : 'flex:' + own(rest);
    case 'grid': {
      const cut = /^(cols|rows|flow)-(.+)$/.exec(rest);
      if (!cut) return null;
      if (cut[1] === 'flow') return 'grid-auto-flow:' + cut[2].replace('col', 'column').replace('-', ' ');
      return `grid-template-${cut[1] === 'cols' ? 'columns' : 'rows'}:${own(cut[2]) ?? (/^\d+$/.test(cut[2]) ? `repeat(${cut[2]},minmax(0,1fr))` : 'none')}`;
    }
    case 'col': case 'row': {
      const cut = /^(span|start|end)-(.+)$/.exec(rest), line = head === 'col' ? 'grid-column' : 'grid-row';
      return cut === null ? null : cut[1] === 'span' ? `${line}:${cut[2] === 'full' ? '1/-1' : `span ${cut[2]}/span ${cut[2]}`}` : `${line}-${cut[1]}:${own(cut[2]) ?? cut[2]}`;
    }
    case 'aspect': return { square: 'aspect-ratio:1/1', video: 'aspect-ratio:16/9', auto: 'aspect-ratio:auto' }[rest] ?? (own(rest) === null ? null : 'aspect-ratio:' + own(rest));
    case 'overflow': case 'overscroll': { const cut = /^(?:([xy])-)?([a-z]+)$/.exec(rest); return cut === null ? null : `${head === 'overflow' ? 'overflow' : 'overscroll-behavior'}${cut[1] ? '-' + cut[1] : ''}:${cut[2]}`; }
    case 'cursor': return 'cursor:' + (own(rest) ?? rest);
    case 'duration': case 'delay': return numbered(rest) === null ? null : `transition-${head}:${own(rest) ?? rest + 'ms'}`;
    case 'rotate': return numbered(rest) === null ? null : `rotate:${sign}${own(rest) ?? rest + 'deg'}`;
    case 'scale': { const cut = /^(?:([xy])-)?(.+)$/.exec(rest), value = own(cut[2]) ?? (numbered(cut[2]) === null ? null : cut[2] / 100); return value === null ? null : cut[1] === 'x' ? `scale:${sign}${value} 1` : cut[1] === 'y' ? `scale:1 ${sign}${value}` : `scale:${sign}${value}`; }
    case 'translate': { const cut = /^([xy])-(.+)$/.exec(rest), value = cut && lengthOf(cut[2], ''); return value ? `--tf-${cut[1]}:${minus ? `calc(${value} * -1)` : value};translate:var(--tf-x,0) var(--tf-y,0)` : null; }
    case 'blur': return BLUR[rest] === undefined && own(rest) === null ? null : `filter:blur(${own(rest) ?? BLUR[rest]})`;
    case 'backdrop': { const cut = /^blur(?:-(.+))?$/.exec(rest), value = cut && (own(cut[1] ?? '') ?? BLUR[cut[1] ?? '']); return value ? `-webkit-backdrop-filter:blur(${value});backdrop-filter:blur(${value})` : null; }
    case 'drop': return rest.startsWith('shadow') ? `filter:${rest === 'shadow-lg' ? 'drop-shadow(0 10px 8px rgb(0 0 0/.04)) drop-shadow(0 4px 3px rgb(0 0 0/.1))' : own(rest.slice(7)) ? `drop-shadow(${own(rest.slice(7))})` : 'drop-shadow(0 1px 2px rgb(0 0 0/.1)) drop-shadow(0 1px 1px rgb(0 0 0/.06))'}` : null;
    case 'brightness': case 'contrast': case 'saturate': return numbered(rest) === null ? null : `filter:${head}(${own(rest) ?? rest / 100})`;
    case 'fill': case 'stroke': case 'accent': case 'caret': case 'decoration': { const colour = colourOf(rest); return colour === null ? (head === 'stroke' && numbered(rest) !== null ? 'stroke-width:' + numbered(rest) : null) : `${{ fill: 'fill', stroke: 'stroke', accent: 'accent-color', caret: 'caret-color', decoration: 'text-decoration-color' }[head]}:${colour}`; }
    case 'line': { const cut = /^clamp-(\d+)$/.exec(rest); return cut ? `overflow:hidden;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:${cut[1]}` : null; }
    case 'columns': return numbered(rest) === null ? null : 'columns:' + numbered(rest);
    case 'animate': return own(rest) === null ? null : 'animation:' + own(rest);
    case 'content': return own(rest) === null ? null : 'content:' + own(rest);
    default: return null;
  }
}
const escaped = (name) => name.replace(/[^a-zA-Z0-9_-]/g, (mark) => '\\' + mark).replace(/^(-?)(\d)/, '$1\\3$2 ');

export function ruleOf(name) {
  const parts = [];
  let depth = 0, from = 0;
  for (let at = 0; at < name.length; at += 1) { const mark = name[at]; if (mark === '[') depth += 1; else if (mark === ']') depth -= 1; else if (mark === ':' && depth === 0) { parts.push(name.slice(from, at)); from = at + 1; } }
  let core = name.slice(from), strong = '';
  if (core.startsWith('!')) { core = core.slice(1); strong = ' !important'; }
  let selector = '.' + escaped(name), around = '';
  const between = /^(space|divide)-([xy])(?:-(.+))?$/.exec(core);
  let body;
  if (between) {
    const [, kind, way, much] = between, value = kind === 'space' ? lengthOf(much ?? '', '') : (much ?? '1') + 'px', side = way === 'x' ? 'left' : 'top';
    selector += '>:not([hidden])~:not([hidden])';
    body = value === null ? null : kind === 'space' ? `margin-${side}:${value}` : `border-${side}-width:${value}`;
  } else if (core.startsWith('divide-')) { const colour = colourOf(core.slice(7)); selector += '>:not([hidden])~:not([hidden])'; body = colour === null ? null : 'border-color:' + colour; } else body = bodyOf(core);
  if (body === null || body === undefined || body === '') return null;
  for (const part of parts) {
    if (VARIANTS[part]) selector += VARIANTS[part];
    else if (part.startsWith('group-') && VARIANTS[part.slice(6)]) selector = `.group${VARIANTS[part.slice(6)]} ${selector}`;
    else if (WIDTHS[part]) around = `@media (min-width:${WIDTHS[part]}px)`;
    else if (part.startsWith('max-') && WIDTHS[part.slice(4)]) around = `@media (max-width:${WIDTHS[part.slice(4)] - 0.02}px)`;
    else if (part === 'motion-reduce') around = '@media (prefers-reduced-motion:reduce)';
    else if (part === 'portrait' || part === 'landscape') around = `@media (orientation:${part})`;
    else if (part !== 'dark') return null;
  }
  if (strong) body = body.split(';').map((line) => line + strong).join(';');
  const rule = `${selector}{${body}}`;
  return { rule: around ? `${around}{${rule}}` : rule, order: around ? 2 + (WIDTHS[parts.find((part) => WIDTHS[part])] ?? 0) : parts.length > 0 ? 1 : 0 };
}

export function makeUtilities() {
  const seen = new Set(), rules = [];
  return {
    learn(html) {
      let grew = false;
      for (const [, , list] of html.matchAll(/\bclass=(["'])([^]*?)\1/g)) for (const name of list.split(/\s+/)) {
        if (name === '' || seen.has(name)) continue;
        seen.add(name);
        const made = ruleOf(name);
        if (made !== null) { rules.push(made); grew = true; }
      }
      return grew;
    },
    text() { return [...rules].sort((a, b) => a.order - b.order).map(({ rule }) => rule).join('\n'); },
  };
}

export const BASE = `
*,::before,::after{box-sizing:border-box;border-width:0;border-style:solid;border-color:#e5e7eb}
h1,h2,h3,h4,h5,h6{font-size:inherit;font-weight:inherit}
blockquote,dl,dd,h1,h2,h3,h4,h5,h6,hr,figure,p,pre,ol,ul,menu,fieldset{margin:0;padding:0}
ol,ul,menu{list-style:none}
a{color:inherit;text-decoration:inherit}
b,strong{font-weight:bolder}
button,input,optgroup,select,textarea{font:inherit;color:inherit;margin:0;padding:0;letter-spacing:inherit}
button,input[type=button],input[type=submit]{background-color:transparent;background-image:none;cursor:pointer;-webkit-appearance:button}
:disabled{cursor:default}
img,svg,video,canvas,audio,iframe,embed,object{display:block;vertical-align:middle}
img,video{max-width:100%;height:auto}
[hidden]{display:none}
@keyframes spin{to{transform:rotate(360deg)}}
@keyframes ping{75%,100%{transform:scale(2);opacity:0}}
@keyframes pulse{50%{opacity:.5}}
@keyframes bounce{0%,100%{transform:translateY(-25%);animation-timing-function:cubic-bezier(.8,0,1,1)}50%{transform:none;animation-timing-function:cubic-bezier(0,0,.2,1)}}
`;
export const layered = (utilities) => `@layer base,utilities;@layer base{${BASE}}@layer utilities{${utilities}}`;
