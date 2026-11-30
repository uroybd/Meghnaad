import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { ICON_NAME } from './appsettings';
import UDA_ICON_SET from './udaIcons.json';

// The icons a UDA may have, and a transformation's `:icon[…]` the terminal can draw: each must be a Lucide icon, since
// the web and the phone draw it as one (the terminal's table, `uda_icon` in crates/tui, has a test of its own).
describe('the UDA icon set', () => {
  it('is Lucide names, each once, in order', () => {
    const icons = join(__dirname, '../../../node_modules/@lucide/svelte/dist/icons');
    for (const name of UDA_ICON_SET) {
      expect(ICON_NAME.test(name), name).toBe(true);
      expect(existsSync(join(icons, `${name}.svelte`)), name).toBe(true);
    }
    expect(new Set(UDA_ICON_SET).size).toBe(UDA_ICON_SET.length);
    expect([...UDA_ICON_SET].sort()).toEqual(UDA_ICON_SET);
  });
});
