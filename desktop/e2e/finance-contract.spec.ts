import { expect, test } from '@playwright/test';
import state from '../fixtures/preview-state.json' with { type: 'json' };

for (const observed of [false, true]) {
  test(`finance and contract readouts preserve ${observed ? 'observed text' : 'unknown fields'}`, async ({ page }) => {
    const wage = '75\u00a0bin ₺ aylık';
    await page.addInitScript(({ state, observed, wage }) => {
      const host = window as unknown as {
        isTauri: boolean;
        __TAURI_INTERNALS__: { invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>; transformCallback: (callback: unknown) => number; unregisterCallback: (id: number) => void };
      };
      host.isTauri = true;
      host.__TAURI_INTERNALS__ = {
        transformCallback: () => 1,
        unregisterCallback: () => {},
        invoke: async (command, args) => {
          switch (command) {
            case 'dashboard': return { ...state.dashboards[0], source: 'manual', finances: observed ? { clubId: 1234, balanceDisplay: '8,5 milyon ₺ <örnek>', transferBudgetDisplay: '2 milyon ₺' } : undefined };
            case 'list_players': return state.page;
            case 'list_shortlists': return state.shortlists;
            case 'get_player': {
              const detail = state.details.find(d => d.player.id === args?.id);
              return detail && { ...detail, player: { ...detail.player, contract: observed ? { wageDisplay: wage, endDateDisplay: '30/6/2032' } : undefined } };
            }
            case 'player_history': return state.histories.find(h => h.id === args?.id)?.history;
            case 'conversation': return { scope: 'synthetic-domain-readout-test', club: 'KUTRA FC', source: 'manual', capturedAt: state.dashboards[0].capturedAt, model: null, messages: [], busy: false, live: '', activeTurnId: null, models: [], error: null };
            case 'game_link_status': return { enabled: false, available: false, message: 'Bağlantı kapalı.' };
            case 'live_game_status': return null;
            case 'plugin:event|listen': return 1;
            case 'plugin:event|unlisten': return;
            case 'frontend_ready': return;
            default: throw new Error(`Unexpected domain-test command: ${command}`);
          }
        },
      };
    }, { state, observed, wage });
    await page.goto('/');
    await page.getByRole('button', { name: 'Veri & bağlantı', exact: true }).click();
    const finances = page.getByRole('region', { name: 'Kulüp finansı', exact: true });
    await expect(finances).toBeVisible();
    await expect(finances.locator('dd').nth(0)).toHaveText(observed ? '8,5 milyon ₺ <örnek>' : 'Bilinmiyor');
    await expect(finances.locator('dd').nth(1)).toHaveText(observed ? '2 milyon ₺' : 'Bilinmiyor');
    await expect(finances.locator('dd').nth(2)).toHaveText('Bilinmiyor');
    await expect(finances.locator('örnek')).toHaveCount(0);
    await page.getByRole('button', { name: 'Kadro', exact: true }).click();
    await page.getByRole('button', { name: 'Deniz Arslan ayrıntıları', exact: true }).click();
    const contract = page.getByRole('region', { name: 'Sözleşme', exact: true });
    await expect(contract).toBeVisible();
    expect(await contract.locator('dd').nth(0).textContent()).toBe(observed ? wage : 'Bilinmiyor');
    await expect(contract.locator('dd').nth(1)).toHaveText(observed ? '30/6/2032' : 'Bilinmiyor');
    await expect(contract.locator('dd').nth(2)).toHaveText('Bilinmiyor');
  });
}
