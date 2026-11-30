// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import AppearancePanel from './AppearancePanel.svelte';
import { parseSettings, type Appearance } from './appsettings';
import { store } from './store.svelte';
import type { ConfigResponse } from './types';

let app: ReturnType<typeof mount> | null = null;
afterEach(() => {
  if (app) unmount(app);
  app = null;
  document.body.innerHTML = '';
  store.config = null;
  store.appSettings = null;
  vi.restoreAllMocks();
});

const jira = { match: '\\b(BOR-\\d+)\\b', replace: '[$1](https://j.example/$1)', fields: ['description'] };

function draw(transformations: unknown[] = [], more: Record<string, unknown> = {}) {
  store.appSettings = parseSettings(JSON.stringify({ appearance: { transformations, ...more } }));
  store.config = {
    colors: {},
    config: {
      udas: { jira: { name: 'jira', type: 'string', label: 'Jira', values: [], default: null } },
      settings: {},
      reports: {},
    },
  } as unknown as ConfigResponse;
  app = mount(AppearancePanel, { target: document.body, props: {} });
  flushSync();
}

const type = (el: HTMLInputElement, value: string) => {
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
};
const button = (name: string) =>
  [...document.querySelectorAll('button')].find((b) => b.textContent?.includes(name) || b.ariaLabel === name)!;
const apply = () => button('Apply');

describe('the Transformations section', () => {
  it('shows the saved rules with the text fields to tick, string UDAs among them', () => {
    draw([jira]);
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Match"]')!.value).toBe(jira.match);
    const fields = [...document.querySelectorAll('[aria-label="Fields for transformation 1"] label')].map((l) => [
      l.textContent?.trim(),
      l.querySelector('input')!.checked,
    ]);
    expect(fields).toEqual([
      ['description', true],
      ['annotations', false],
      ['jira', false],
    ]);
  });

  it('adds a rule, says what the engine finds wrong with it, and saves it once it is right', async () => {
    draw();
    const save = vi.spyOn(store, 'saveAppearance').mockResolvedValue();
    button('Add a transformation').click();
    flushSync();
    type(document.querySelector<HTMLInputElement>('input[aria-label="Match"]')!, '(');
    const card = document.querySelector('fieldset.rule')!;
    expect(card.classList.contains('bad')).toBe(true);
    expect(card.querySelector('ul.err')?.textContent).not.toContain('transformation 1:');
    expect(apply().disabled).toBe(true);
    type(document.querySelector<HTMLInputElement>('input[aria-label="Match"]')!, jira.match);
    type(document.querySelector<HTMLInputElement>('input[aria-label="Replace"]')!, jira.replace);
    expect(document.querySelector('ul.err')).toBeNull();
    apply().click();
    await vi.waitFor(() => expect(save).toHaveBeenCalled());
    expect((save.mock.calls[0][0] as Appearance).transformations).toEqual([jira]);
  });

  it('reorders and removes rules', () => {
    draw([jira, { ...jira, match: 'two' }]);
    const matches = () =>
      [...document.querySelectorAll<HTMLInputElement>('input[aria-label="Match"]')].map((i) => i.value);
    document.querySelectorAll<HTMLButtonElement>('button[aria-label="Move down"]')[0].click();
    flushSync();
    expect(matches()).toEqual(['two', jira.match]);
    button('Remove transformation 1').click();
    flushSync();
    expect(matches()).toEqual([jira.match]);
  });

  it('draws each rule as a card of its own, with what its kind takes', async () => {
    draw([jira, { kind: 'trim', fields: ['jira'] }]);
    const cards = [...document.querySelectorAll('fieldset.rule')];
    expect(cards.map((c) => c.querySelector('legend')?.textContent)).toEqual(['Transformation 1', 'Transformation 2']);
    expect(cards[1].querySelector('input[aria-label="Match"]')).toBeNull();
    const save = vi.spyOn(store, 'saveAppearance').mockResolvedValue();
    const kind = document.querySelector<HTMLSelectElement>('select[aria-label="Kind of transformation 1"]')!;
    kind.value = 'case';
    kind.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(cards[0].querySelector('input[aria-label="Match"]')).toBeNull();
    // No "to" yet: the engine says so under the card, and Apply waits.
    expect(cards[0].querySelector('ul.err')?.textContent).toContain('to must be one of');
    expect(apply().disabled).toBe(true);
    const to = cards[0].querySelector<HTMLSelectElement>('select[aria-label="To"]')!;
    to.value = 'title';
    to.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(cards[0].querySelector('ul.err')).toBeNull();
    apply().click();
    await vi.waitFor(() => expect(save).toHaveBeenCalled());
    expect((save.mock.calls[0][0] as Appearance).transformations).toEqual([
      { kind: 'case', from: 'any', to: 'title', fields: ['description'] },
      { kind: 'trim', fields: ['jira'] },
    ]);
  });
});

describe('the Cards section', () => {
  it('offers an icon for each UDA while card icons are on, none chosen yet', async () => {
    draw([], { cardIcons: true });
    const save = vi.spyOn(store, 'saveAppearance').mockResolvedValue();
    const pick = button('Icon for jira: none, choose one');
    expect(pick).toBeDefined();
    pick.click();
    flushSync();
    [...document.querySelectorAll<HTMLButtonElement>('.pop button')].find((b) => b.title === 'gauge')!.click();
    flushSync();
    expect(button('Icon for jira: gauge')).toBeDefined();
    apply().click();
    await vi.waitFor(() => expect(save).toHaveBeenCalled());
    expect((save.mock.calls[0][0] as Appearance).udaIcons).toEqual({ jira: 'gauge' });
  });

  it('offers none while card icons are off', () => {
    draw();
    expect(button('Icon for jira: none, choose one')).toBeUndefined();
  });
});
