import { describe, expect, it } from 'vitest';
import {
  CHART_COLOR_NAMES,
  chartColor,
  chartProps,
  choiceColor,
  choiceOf,
  hueOf,
  pillColor,
  contrast,
  css,
  defaultSeriesColor,
  defaultSeriesName,
  look,
  namedColorHex,
  paletteHex,
  readable,
  rowVars,
  valueColors,
} from './colors';

describe('paletteHex', () => {
  it('draws the colour cube and the grays exactly, as xterm does', () => {
    expect(paletteHex(16, false)).toBe('#000000'); // rgb000
    expect(paletteHex(196, false)).toBe('#ff0000'); // rgb500
    expect(paletteHex(46, true)).toBe('#00ff00'); // rgb050
    expect(paletteHex(231, false)).toBe('#ffffff'); // rgb555
    expect(paletteHex(67, false)).toBe('#5f87af'); // rgb123
    expect(paletteHex(232, false)).toBe('#080808'); // gray0
    expect(paletteHex(244, false)).toBe('#808080'); // gray12
    expect(paletteHex(255, false)).toBe('#eeeeee'); // gray23
  });

  it('draws the basic sixteen in a softer palette that follows the page', () => {
    for (const i of [1, 2, 3, 4, 5, 6]) expect(paletteHex(i, false)).not.toBe(paletteHex(i, true));
    expect(paletteHex(1, false)).not.toBe('#ff0000');
    expect(paletteHex(1, false)).toBe('#cf5360');
  });
});

describe('readable', () => {
  it('leaves a colour that can be read alone and moves one that cannot', () => {
    expect(readable('#cf5360', '#ffffff')).toBe('#cf5360');
    // Near-white text on a white page is pulled toward black until it shows.
    const c = readable('#eeeeee', '#ffffff');
    expect(contrast(c, '#ffffff')).toBeGreaterThanOrEqual(3);
    // And the other way round on a dark page.
    const d = readable('#080808', '#1c1d17');
    expect(contrast(d, '#1c1d17')).toBeGreaterThanOrEqual(3);
  });
});

describe('look', () => {
  it('has nothing to say for no style', () => {
    expect(look(undefined, false)).toBeNull();
    expect(css(look(null, false))).toBe('');
  });

  it('a foreground alone is the colour, readable on the page', () => {
    const l = look({ fg: 255 }, false)!; // color255, near white: a terminal's choice for a dark screen
    expect(l.background).toBeUndefined();
    expect(contrast(l.color!, '#ffffff')).toBeGreaterThanOrEqual(3);
  });

  it('a background alone gets text that can be read on it', () => {
    for (const dark of [false, true]) {
      for (const bg of [2, 4, 10, 166, 17, 234]) {
        const l = look({ bg }, dark)!;
        expect(contrast(l.color!, l.background!)).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('the basic backgrounds are tinted into the page, but a swatch shows them as they are', () => {
    const tinted = look({ bg: 1 }, false)!.background!;
    const solid = look({ bg: 1 }, false, undefined, true)!.background!;
    expect(solid).toBe(paletteHex(1, false));
    expect(tinted).not.toBe(solid);
    // The cube is never tinted.
    expect(look({ bg: 196 }, false)!.background).toBe('#ff0000');
  });

  it('a gray background is a shade from the page: a faint stripe on a light page, not a dark bar', () => {
    // Taskwarrior's default `color.alternate=on gray2` (index 234).
    expect(look({ bg: 234 }, false)!.background).toBe('#e3e3e3');
    expect(look({ bg: 234 }, true)!.background).toBe('#1c1c1c');
    // A swatch still shows the gray as it is.
    expect(look({ bg: 234 }, false, undefined, true)!.background).toBe('#1c1c1c');
  });

  it('inverse swaps the two', () => {
    const l = look({ fg: 196, bg: 46, inverse: true }, false, undefined, true)!;
    expect(l.background).toBe('#ff0000');
    expect(l.color).not.toBeUndefined();
  });

  it('bold and underline pass through', () => {
    const l = look({ bold: true, underline: true, fg: 1 }, false)!;
    expect(css(l)).toContain('font-weight:700');
    expect(css(l)).toContain('text-decoration:underline');
  });
});

describe('rowVars', () => {
  it('turns a look into the custom properties a table row hands its cells', () => {
    expect(rowVars(null)).toBe('');
    const v = rowVars(look({ bold: true, fg: 1 }, false));
    expect(v).toContain('--row-fg:');
    expect(v).toContain('--row-weight:700');
    expect(v).not.toContain('--row-bg');
  });
});

describe('chartProps', () => {
  it('names each colour for the charts, with dots as dashes, and leaves out what is not set', () => {
    const p = chartProps(
      { 'calendar.today': { bold: true, bg: 4 }, 'calendar.due.today': { fg: 3 }, 'history.add': {} },
      false,
    );
    expect(Object.keys(p).sort()).toEqual([
      '--cc-calendar-due-today-fg',
      '--cc-calendar-today-bg',
      '--cc-calendar-today-fg',
      '--cc-calendar-today-w',
    ]);
    expect(chartProps(undefined, false)).toEqual({});
  });
});

describe('the colours a chart is given by name', () => {
  it('are the basic colours of the page’s palette, and follow a light and a dark page', () => {
    expect(namedColorHex('red', false)).toBe(paletteHex(1, false));
    expect(namedColorHex(' Bright Blue ', true)).toBe(paletteHex(12, true));
    expect(namedColorHex('red', true)).not.toBe(namedColorHex('red', false));
    expect(namedColorHex('puce', false)).toBeNull();
  });

  it('are offered without black and white, which would vanish on one page or the other', () => {
    expect(CHART_COLOR_NAMES).toHaveLength(12);
    expect(CHART_COLOR_NAMES).not.toContain('black');
    expect(CHART_COLOR_NAMES).not.toContain('white');
    for (const n of CHART_COLOR_NAMES) expect(namedColorHex(n, false), n).toMatch(/^#[0-9a-f]{6}$/);
  });

  it('can be a name or a value, and nothing else', () => {
    expect(chartColor('green', false)).toBe(paletteHex(2, false));
    expect(chartColor('#2da44e', true)).toBe('#2da44e');
    expect(chartColor('puce', false)).toBeUndefined();
    expect(chartColor(undefined, false)).toBeUndefined();
  });

  it('are what a series takes when it names none: blue first, and round again after the last', () => {
    expect(defaultSeriesColor(0, false)).toBe(namedColorHex('blue', false));
    expect(defaultSeriesName(1)).toBe('red');
    expect(defaultSeriesColor(9, false)).toBe(defaultSeriesColor(0, false));
  });
});

describe('the colour of each value of a UDA', () => {
  const labels = [{ key: 'H' }, { key: 'M' }, { key: 'L' }, { key: '' }, { key: 'X' }];
  const colors = {
    'uda.priority.H': { fg: 9 },
    'uda.priority.M': { bg: 4 },
    'uda.priority.none': { fg: 2 },
    // A rule for every value of a UDA, a project's and a tag's are not the colour of a value.
    'uda.priority': { fg: 5 },
    'project.Home': { fg: 6 },
  };

  it('is the one the taskrc gives that value, by its position', () => {
    const got = valueColors('priority', labels, colors, false);
    expect(got[0]).toBe(paletteHex(9, false));
    expect(got[1]).toBe(paletteHex(4, false));
    // A task with none of it is the `none` rule's; a value with no rule has none, and the chart's own colour is used.
    expect(got[3]).toBe(paletteHex(2, false));
    expect([got[2], got[4]]).toEqual([undefined, undefined]);
  });

  it('has none for what is not grouped by a UDA, or when the taskrc has no colours', () => {
    expect(valueColors('project', labels, colors, false).every((c) => c === undefined)).toBe(true);
    expect(valueColors(undefined, labels, colors, false).every((c) => c === undefined)).toBe(true);
    expect(valueColors('priority', labels, undefined, false).every((c) => c === undefined)).toBe(true);
  });

  it('is moved toward readable when the page would swallow it, and follows a dark page', () => {
    const white = valueColors('priority', [{ key: 'H' }], { 'uda.priority.H': { fg: 15 } }, false)[0]!;
    expect(contrast(white, '#ffffff')).toBeGreaterThanOrEqual(1.8);
    expect(valueColors('priority', [{ key: 'H' }], colors, true)[0]).toBe(paletteHex(9, true));
  });
});

describe('a UDA value as a pill (spec 0034)', () => {
  it('is where the value is among the choices, -1 for none, nothing for an empty value or a UDA without choices', () => {
    expect(choiceOf(['S', 'M', 'L'], 'M')).toBe(1);
    expect(choiceOf(['S', 'M', 'L'], 'XL')).toBe(-1);
    expect(choiceOf(['S', 'M', 'L'], '')).toBeUndefined();
    expect(choiceOf([], 'x')).toBeUndefined();
  });
  it('takes a chart’s colour by its place, the taskrc’s own first, none for a value not among them', () => {
    expect(choiceColor('size', 'S', 0, undefined, false)).toBe(defaultSeriesColor(0, false));
    expect(choiceColor('size', 'M', 1, undefined, true)).toBe(defaultSeriesColor(1, true));
    expect(choiceColor('size', 'L', 2, { 'uda.size.L': { fg: 5 } }, false)).not.toBe(defaultSeriesColor(2, false));
    expect(choiceColor('size', 'XL', -1, undefined, false)).toBeNull();
  });
  it('is drawn from the engine’s look (spec 0042): the taskrc’s style, else its place, grey for none', () => {
    const roles = (place: string) => ['uda.size', 'uda.size.M', `choice.${place}`];
    expect(pillColor({ roles: roles('1') }, false)).toBe(defaultSeriesColor(1, false));
    expect(pillColor({ roles: roles('1'), style: { fg: 5 } }, true)).toBe(hueOf({ fg: 5 }, true));
    // Only a background: that is its colour, as the terminal and the phone take it.
    expect(pillColor({ roles: roles('1'), style: { bg: 4 } }, false)).toBe(hueOf({ fg: 4 }, false));
    expect(pillColor({ roles: roles('other'), style: { fg: 5 } }, false)).toBeNull();
    expect(pillColor({ roles: ['urgency', 'urgency.crit'] }, false)).toBeNull();
    expect(pillColor(undefined, false)).toBeNull();
  });
});
