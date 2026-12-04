import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

// Exercise rendering of host-origin metadata with unchanged Rust-generated
// player rows and analyses. This is not evidence of real game extraction.
const state = JSON.parse(readFileSync(new URL('../fixtures/preview-state.json', import.meta.url), 'utf8'));
const capturedAt = '2026-11-06T20:00:00Z';

for (const source of ['manual', 'live'] as const) {
  test(`${source} origin stays explicit and a chat listener never means game attachment`, async ({ page }) => {
    await page.addInitScript(({ state, source, capturedAt }) => {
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
            case 'dashboard': return { ...state.dashboards[0], source, capturedAt, gameDate: '2026-06-29' };
            case 'list_players': return state.page;
            case 'list_shortlists': return state.shortlists;
            case 'get_player': return state.details.find((d: { player: { id: number } }) => d.player.id === args?.id);
            case 'player_history': return state.histories.find((h: { id: number }) => h.id === args?.id)?.history;
            case 'conversation': return { scope: 'synthetic-provenance-render-test', club: 'KUTRA FC', source, capturedAt, model: null, messages: [], busy: false, live: '', activeTurnId: null, models: [], error: null };
            case 'game_link_status': return { enabled: true, available: true, message: 'Synthetic listener status' };
            case 'live_game_status': return null;
            case 'plugin:event|listen': return 1;
            case 'plugin:event|unlisten': return;
            case 'frontend_ready': return;
            default: throw new Error(`Unexpected render-test command: ${command}`);
          }
        },
      };
    }, { state, source, capturedAt });
    await page.goto('/');
    const banner = page.locator('.source-banner');
    await expect(banner.getByText(source === 'live' ? 'FM27 VERİSİ' : 'MANUEL VERİ', { exact: true })).toBeVisible();
    await expect(banner.getByText('ÖRNEK VERİ', { exact: true })).toHaveCount(0);
    await expect(banner).toContainText(source === 'live' ? 'FM27 kadron çalışma alanında.' : 'Manuel kadroyla çalışıyorsun.');
    if (source === 'live') {
      await expect(banner.locator('time')).toHaveAttribute('datetime', capturedAt);
      await expect(page.locator('.workspace-footer')).toContainText('Son alınan kadro gösteriliyor');
    } else {
      await expect(banner.locator('time')).toHaveCount(0);
    }
    await expect(page.locator('.workspace-footer')).not.toContainText('Canlı oyun bağlantısı yok');

    await page.getByRole('button', { name: 'Kadro', exact: true }).click();
    await page.getByRole('button', { name: 'Deniz Arslan ayrıntıları', exact: true }).click();
    const profile = page.getByRole('dialog');
    await profile.getByLabel('CA/PA ve gizli özellikleri göster').check();
    await expect(profile).toContainText(source === 'live' ? 'Yalnızca oyundan alınan değerler gösterilir.' : 'Yalnızca dosyada bulunan değerler gösterilir.');
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'AI asistan', exact: true }).click();
    await expect(page.locator('.chat-welcome')).toContainText(source === 'live' ? 'FM27’den alınan son kadroyu' : 'İçe aktardığın kadroyu');

    await page.getByRole('button', { name: 'Veri & bağlantı', exact: true }).click();
    await expect(page.getByText(source === 'live' ? 'FM27’den alınan son kadro' : 'Manuel içe aktarılan kadro', { exact: true })).toBeVisible();
    await expect(page.getByText('Bağlantı durumu doğrulanmadı', { exact: true })).toBeVisible();
    await expect(page.getByText('Yerel sohbet bağlantısı açık.', { exact: true })).toBeVisible();
    await expect(page.getByText('Synthetic listener status', { exact: true })).toHaveCount(0);
  });
}
