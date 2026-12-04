import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';

const html = readFileSync(new URL('../crates/fm27-native/src/overlay.html', import.meta.url), 'utf8');
const preview = JSON.parse(readFileSync(new URL('../fixtures/preview-state.json', import.meta.url), 'utf8'));
const squad = JSON.parse(readFileSync(new URL('../fixtures/demo-squad.json', import.meta.url), 'utf8'));

async function panel(page: Page, financials = false, edits: 'none' | 'allow' | 'deny' = 'none') {
  await page.setViewportSize({ width: 420, height: 650 });
  // A renderer/transport fixture only. Its data is the Rust-generated fictional
  // demo; these tests never claim a native game connection or a real AI reply.
  await page.addInitScript(({ preview, squad, financials, edits }) => {
    const target = window as unknown as {
      fmAssistant: { receive(event: unknown): void };
      panelRequests: { id: number; method: string; params: { search?: string; offset?: number; id?: number } }[];
      panelHoldPage?: boolean;
      panelHoldEdits?: boolean;
    };
    target.panelRequests = [];
    // Editor tests explicitly mock the authenticated "live" transport branch;
    // all players and receipts remain fictional, with no actual native calls.
    const metadata = { club: squad.club, source: edits === 'none' ? 'demo' : 'live', capturedAt: squad.capturedAt, rosterRevision: 'fixture:1', gameDate: squad.gameDate, playerCount: squad.players.length,
      finances:financials?{clubId:7,balanceDisplay:'12M ₺',transferBudgetDisplay:'2M ₺',remainingWageBudgetDisplay:'100B ₺ aylık'}:null };
    let editSequence = 0;
    const editValues:Record<string,boolean|number>={keepHistoryAfterRetirement:false,currentAbility:165,potentialAbility:170,conditionPercent:87,clubBalance:76068832,clubTransferBudget:8590319,clubWeeklyWageBudget:2395158};
    const editUnits:Record<string,string>={keepHistoryAfterRetirement:'boolean',currentAbility:'ability',potentialAbility:'ability',conditionPercent:'conditionPercent',clubBalance:'moneyGbp',clubTransferBudget:'moneyGbp',clubWeeklyWageBudget:'weeklyWageGbp'};
    const journal: Record<string, any>[] = [];
    if(financials) preview.details[0].player.contract={wageDisplay:'20B ₺ aylık',endDateDisplay:'30/6/2028',timeRemainingDisplay:'2 yıl'};
    Object.defineProperty(window, 'webkit', { value: { messageHandlers: { fmAssistant: { postMessage(raw: string) {
      const request = JSON.parse(raw); target.panelRequests.push(request);
      if (request.method === 'captureRoster') return;
      if (request.method === 'rosterPage' && target.panelHoldPage) return;
      if (request.method === 'gameEdits' && target.panelHoldEdits) return;
      queueMicrotask(() => {
        if (request.method === 'ready') {
          target.fmAssistant.receive({ type: 'snapshot', connected: true, summary: metadata,
            state: { ...metadata, messages: [], models: [], busy: false, live: '', model: null, shortened: false } });
          return;
        }
        let result = null;
        if (request.method === 'rosterPage') {
          const players = request.params.search ? preview.page.players.filter((player: { id: number }) => player.id === 1) : preview.page.players;
          result = { ...metadata, page: { total: players.length, offset: 0, players } };
        }
        if (request.method === 'rosterPlayer') result = { ...metadata, detail: preview.details.find((detail: { player: { id: number } }) => detail.player.id === request.params.id) };
        if (request.method === 'gameEdits') {
          const action = request.params;
          if (action.action === 'inspect') {
            const field=action.field ?? 'keepHistoryAfterRetirement';
            result = { field, unit:editUnits[field], playerId: action.playerId, playerName: 'Fixture player', value: editValues[field], canEdit: edits === 'allow',
              context: { careerId: null, sessionId: '12'.repeat(16), nativeContextId: '34'.repeat(32), captureRevision: metadata.rosterRevision, playerUid: action.playerId,...(field.startsWith('club')?{clubId:7}:{}) }, message: edits === 'deny' ? 'Bu alan için oyun izni yok.' : 'Kurgusal taşıma testi.' };
          }
          if (action.action === 'journal') result = journal.filter(entry => entry.request.context.playerUid === action.playerId);
          if (action.action === 'apply' || action.action === 'undo') {
            const previous = journal.find(entry => entry.operationId === action.operationId);
            const change = action.action === 'apply' ? action.request : { context: previous!.request.context, field: previous!.request.field, expectedBefore: previous!.request.requestedAfter, requestedAfter: previous!.request.expectedBefore };
            const entry = { operationId: String(++editSequence).padStart(32, '0'), request: change, nativeBefore: change.expectedBefore, nativeAfter: change.requestedAfter,
              direction: action.action, undoOf: previous?.operationId || null, state: 'confirmed', indeterminateReason: null, readback: { before: change.expectedBefore, after: change.requestedAfter, outcome: 'applied' } };
            editValues[change.field] = change.requestedAfter.value;
            if (previous) previous.state = 'undone';
            journal.unshift(entry); result = entry;
          }
        }
        target.fmAssistant.receive({ type: 'reply', id: request.id, ok: true, result });
      });
    } } } } });
  }, { preview, squad, financials, edits });
  await page.route('**/owned-native-panel', route => route.fulfill({ contentType: 'text/html', body: html }));
  await page.goto('/owned-native-panel');
  await expect(page.getByText(edits === 'none' ? 'ÖRNEK VERİ' : 'FM27 VERİSİ', { exact: true })).toBeVisible();
}

test('in-game roster searches and displays the same Rust-generated profile with missing fields', async ({ page }) => {
  await panel(page);
  await page.getByRole('tab', { name: 'Kadro', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Deniz Arslan profilini aç' })).toBeVisible();
  await page.getByRole('searchbox', { name: 'Kadroda oyuncu ara' }).fill('Deniz');
  await page.getByRole('button', { name: 'Ara', exact: true }).click();
  await expect(page.locator('.roster-row')).toHaveCount(1);
  await page.getByRole('button', { name: 'Deniz Arslan profilini aç' }).click();
  await expect(page.getByRole('heading', { name: 'Deniz Arslan', exact: true })).toBeVisible();
  const profile = page.getByRole('article', { name: 'Oyuncu ayrıntıları' });
  await expect(profile.locator('.profile-stat').filter({ hasText: 'Refleks' })).toContainText('16');
  await expect(profile.locator('.profile-stat').filter({ hasText: 'Doğal kondisyon' })).toContainText('Bilinmiyor');
  await expect(profile.locator('.profile-stat').filter({ hasText: 'Kaleci · kapsam' })).toContainText('80,8/100');
  await page.getByRole('checkbox', { name: 'CA/PA ve gizli özellikleri göster' }).check();
  await expect(profile.locator('.profile-stat').filter({ hasText: 'Profesyonellik' })).toContainText('11');
  await expect(profile.locator('.profile-stat').filter({ hasText: 'Baskı altında oyun' })).toContainText('Bilinmiyor');
  await page.getByRole('button', { name: 'Kadroyu göster' }).click();
  await expect(page.locator('.roster-row')).toHaveCount(1);
  const requests = await page.evaluate(() => (window as unknown as { panelRequests: { method: string; params: unknown }[] }).panelRequests);
  expect(requests.some(request => request.method === 'send')).toBe(false);
  expect(requests.find(request => request.method === 'rosterPlayer')?.params).toEqual({ capturedAt: squad.capturedAt, rosterRevision: 'fixture:1', id: 1 });
  await page.getByRole('button', { name: 'Deniz Arslan profilini aç' }).click();
  await page.evaluate(({ capturedAt }) => {
    const target=window as unknown as { panelHoldPage?: boolean; fmAssistant: { receive(event: unknown): void } };
    target.panelHoldPage=true;
    // Same capture date and reused player ID must still invalidate the old
    // profile when a different committed roster replaces it.
    const metadata={club:'Yeni kurgusal kadro',source:'demo',capturedAt,rosterRevision:'fixture:2',gameDate:'2026-07-10',playerCount:24};
    target.fmAssistant.receive({type:'snapshot',connected:true,summary:metadata,state:{...metadata,messages:[],models:[],busy:false,live:'',model:null,shortened:false}});
  }, { capturedAt: squad.capturedAt });
  await expect(page.getByRole('heading', { name: 'Deniz Arslan', exact: true })).toHaveCount(0);
  await expect(page.locator('.roster-row')).toHaveCount(0);
  await expect(page.locator('#roster-list .roster-empty')).toContainText('Kadro yenileniyor');
});

test('capture awaits host completion and persistence with one late receipt', async ({ page }) => {
  await page.clock.install();
  await panel(page);
  await page.getByRole('button', { name: 'Kadroyu al', exact: true }).click();
  await page.clock.fastForward(44_000);
  await expect(page.getByRole('button', { name: 'Kadro alınıyor…' })).toBeDisabled();
  await expect(page.locator('#error')).toBeEmpty();
  await page.evaluate(() => {
    const target = window as unknown as { panelRequests: { id: number; method: string }[]; fmAssistant: { receive(event: unknown): void } };
    const requests = target.panelRequests.filter(request => request.method === 'captureRoster');
    if (requests.length !== 1) throw new Error('A capture must never be retried automatically');
    target.fmAssistant.receive({ type: 'reply', id: requests[0].id, ok: true, result: null });
  });
  await expect(page.getByRole('button', { name: 'Kadroyu al', exact: true })).toBeEnabled();
  await expect(page.locator('#error')).toBeEmpty();
});

test('in-game contract and finances preserve the observed display strings and unknown fields', async ({page})=>{
  await panel(page,true);
  await page.getByRole('tab',{name:'Kadro',exact:true}).click();
  await expect(page.getByRole('button',{name:'Deniz Arslan profilini aç'})).toBeVisible();
  await page.locator('#roster-finance summary').click();
  await expect(page.locator('#finance-fields')).toContainText('100B ₺ aylık');
  await expect(page.locator('#finance-fields .profile-stat').filter({hasText:'Toplam borç'})).toContainText('Bilinmiyor');
  await page.getByRole('button',{name:'Deniz Arslan profilini aç'}).click();
  await expect(page.locator('#player-profile')).toContainText('20B ₺ aylık');
  await expect(page.locator('#player-profile')).toContainText('30/6/2028');
  const methods=await page.evaluate(()=>(window as unknown as {panelRequests:{method:string}[]}).panelRequests.map(request=>request.method));
  expect(methods.every(method=>['ready','rosterPage','rosterPlayer'].includes(method))).toBe(true);
});

test('opening the roster after capture does not request a duplicate page on the next snapshot', async ({ page }) => {
  await panel(page);
  await page.getByRole('button', { name: 'Kadroyu al', exact: true }).click();
  await page.evaluate(() => {
    const target = window as unknown as { panelRequests: { id: number; method: string }[]; fmAssistant: { receive(event: unknown): void } };
    const capture = target.panelRequests.find(request => request.method === 'captureRoster');
    if (!capture) throw new Error('Expected one explicit capture');
    target.fmAssistant.receive({type:'reply',id:capture.id,ok:true,result:null});
  });
  await page.getByRole('tab', { name: 'Kadro', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Deniz Arslan profilini aç' })).toBeVisible();
  await page.evaluate(({ squad }) => {
    const target = window as unknown as { fmAssistant: { receive(event: unknown): void } };
    const metadata={club:squad.club,source:'demo',capturedAt:squad.capturedAt,rosterRevision:'fixture:1',gameDate:squad.gameDate,playerCount:squad.players.length};
    target.fmAssistant.receive({type:'snapshot',connected:true,summary:metadata,state:{...metadata,messages:[],models:[],busy:false,live:'',model:null,shortened:false}});
  }, {squad});
  const pageRequests=await page.evaluate(() => (window as unknown as {panelRequests:{method:string}[]}).panelRequests.filter(request=>request.method==='rosterPage').length);
  expect(pageRequests).toBe(1);
  await expect(page.locator('#error')).toBeEmpty();
});

async function editProfile(page: Page, permission: 'allow' | 'deny' = 'allow') {
  await panel(page, false, permission);
  await page.getByRole('tab', { name: 'Kadro', exact: true }).click();
  await page.getByRole('button', { name: 'Deniz Arslan profilini aç' }).click();
  await expect(page.getByRole('heading', { name: 'Deniz Arslan', exact: true })).toBeVisible();
}

test('mocked editor permission false never enables an apply action', async ({ page }) => {
  await editProfile(page, 'deny');
  await page.getByRole('button', { name: 'Düzenlemeyi hazırla', exact: true }).click();
  await expect(page.locator('#edit-status')).toHaveText('Bu alan için oyun izni yok.');
  await expect(page.locator('#edit-form')).toBeVisible();
  await expect(page.locator('#edit-choice')).toBeDisabled();
  await expect(page.locator('#edit-apply')).toBeDisabled();
  const actions = await page.evaluate(() => (window as unknown as { panelRequests: { method: string; params: { action?: string } }[] }).panelRequests.filter(request => request.method === 'gameEdits').map(request => request.params.action));
  expect(actions).toEqual(['inspect', 'journal']);
});

test('mocked pending edit blocks double click and an unknown result never retries or claims success', async ({ page }) => {
  await editProfile(page);
  await page.getByRole('button', { name: 'Düzenlemeyi hazırla', exact: true }).click();
  await expect(page.getByRole('checkbox', { name: 'Emeklilikten sonra oyuncu geçmişini sakla', exact: true })).toBeEnabled();
  await page.getByRole('checkbox', { name: 'Emeklilikten sonra oyuncu geçmişini sakla', exact: true }).check();
  await expect(page.locator('#edit-preview')).toHaveText('Önce: Kapalı · Sonra: Açık');
  await page.evaluate(() => { (window as unknown as { panelHoldEdits: boolean }).panelHoldEdits = true; });
  await page.getByRole('button', { name: 'Oyuna uygula', exact: true }).dblclick({ force: true });
  await expect(page.getByRole('button', { name: 'Oyuna uygula', exact: true })).toBeDisabled();
  await expect(page.locator('#edit-status')).toHaveText('Oyun sonucu bekleniyor…');
  await expect(page.getByText('Değişiklik oyun tarafından doğrulandı.', { exact: true })).toHaveCount(0);
  await page.evaluate(() => {
    const target = window as unknown as { panelRequests: { id: number; method: string; params: { action?: string } }[]; fmAssistant: { receive(event: unknown): void } };
    const writes = target.panelRequests.filter(request => request.method === 'gameEdits' && request.params.action === 'apply');
    if (writes.length !== 1) throw new Error('Exactly one explicit mock edit must be sent');
    target.fmAssistant.receive({ type: 'reply', id: writes[0].id, ok: false, error: 'Sonuç bilinmiyor. Günlüğü kontrol et.' });
  });
  await expect(page.locator('#edit-form')).toBeHidden();
  await expect(page.locator('#edit-status')).toContainText('Sonuç bilinmiyor');
  await expect(page.getByRole('button', { name: 'Geri al', exact: true })).toHaveCount(0);
  const writes = await page.evaluate(() => (window as unknown as { panelRequests: { method: string; params: { action?: string } }[] }).panelRequests.filter(request => request.method === 'gameEdits' && request.params.action === 'apply').length);
  expect(writes).toBe(1);
});

test('mocked confirmed receipt and explicit undo update the journal only after the reply', async ({ page }) => {
  await editProfile(page);
  await page.getByRole('button', { name: 'Düzenlemeyi hazırla', exact: true }).click();
  await expect(page.getByRole('checkbox', { name: 'Emeklilikten sonra oyuncu geçmişini sakla', exact: true })).toBeEnabled();
  await page.getByRole('checkbox', { name: 'Emeklilikten sonra oyuncu geçmişini sakla', exact: true }).check();
  await page.getByRole('button', { name: 'Oyuna uygula', exact: true }).click();
  await expect(page.locator('#edit-status')).toHaveText('Değişiklik oyun tarafından doğrulandı.');
  await expect(page.locator('#edit-journal')).toContainText('Düzenleme · Doğrulandı · Kapalı → Açık');
  await page.getByRole('button', { name: 'Geri al', exact: true }).click();
  await expect(page.locator('#edit-status')).toHaveText('Geri alma oyun tarafından doğrulandı.');
  await expect(page.locator('#edit-journal')).toContainText('Geri alma · Doğrulandı · Açık → Kapalı');
  await expect(page.locator('#edit-journal')).toContainText('Düzenleme · Geri alındı');
  await expect(page.getByRole('button', { name: 'Geri al', exact: true })).toHaveCount(0);
  const actions = await page.evaluate(() => (window as unknown as { panelRequests: { method: string; params: { action?: string; request?: unknown } }[] }).panelRequests.filter(request => request.method === 'gameEdits'));
  expect(actions.filter(request => request.params.action === 'apply')).toHaveLength(1);
  expect(actions.filter(request => request.params.action === 'undo')).toHaveLength(1);
  expect(actions.find(request => request.params.action === 'apply')?.params.request).toEqual({ context: { careerId: null, sessionId: '12'.repeat(16), nativeContextId: '34'.repeat(32), captureRevision: 'fixture:1', playerUid: 1 }, field: 'keepHistoryAfterRetirement', expectedBefore: { unit: 'boolean', value: false }, requestedAfter: { unit: 'boolean', value: true } });
});

test('mocked late editor response cannot paint a replaced profile or roster revision', async ({ page }) => {
  await editProfile(page);
  await page.evaluate(() => { (window as unknown as { panelHoldEdits: boolean }).panelHoldEdits = true; });
  await page.getByRole('button', { name: 'Düzenlemeyi hazırla', exact: true }).click();
  await page.evaluate(() => {
    const target = window as unknown as { panelHoldPage: boolean; panelRequests: { id: number; method: string }[]; fmAssistant: { receive(event: unknown): void } };
    target.panelHoldPage = true;
    const metadata = { club: 'Yeni kurgusal kadro', source: 'live', capturedAt: '2026-07-10T00:00:00Z', rosterRevision: 'fixture:2', playerCount: 24, gameDate: '2026-07-10' };
    target.fmAssistant.receive({ type: 'snapshot', connected: true, summary: metadata, state: { ...metadata, messages: [], models: [], busy: false, live: '', model: null, shortened: false } });
    const inspect = target.panelRequests.find(request => request.method === 'gameEdits');
    if (!inspect) throw new Error('Expected an explicit mock inspect');
    target.fmAssistant.receive({ type: 'reply', id: inspect.id, ok: true, result: { field: 'keepHistoryAfterRetirement', unit:'boolean', playerId: 1, playerName: 'Old fixture player', value: true, canEdit: true, context: { careerId: null, sessionId: '12'.repeat(16), nativeContextId: '34'.repeat(32), captureRevision: 'fixture:1', playerUid: 1 }, message: 'Stale response must be ignored' } });
  });
  await expect(page.locator('#club')).toHaveText('Yeni kurgusal kadro');
  await expect(page.locator('#player-profile')).toBeHidden();
  await expect(page.locator('#edit-form')).toHaveCount(0);
  await expect(page.getByText('Stale response must be ignored', { exact: true })).toHaveCount(0);
});

test('native numeric editor validates ability integers and retains captured profile values', async ({page})=>{
  await editProfile(page);
  await page.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).selectOption('currentAbility');
  const beforeActions=await page.evaluate(()=>(window as any).panelRequests.filter((r:any)=>r.method==='gameEdits'));
  expect(beforeActions).toHaveLength(0);
  await page.getByRole('button',{name:'Düzenlemeyi hazırla',exact:true}).click();
  const input=page.getByRole('spinbutton',{name:'Mevcut yetenek (CA)',exact:true});
  await expect(input).toHaveValue('165');
  const apply=page.getByRole('button',{name:'Oyuna uygula',exact:true});
  for(const value of ['', '0', '201', '166.5', '1e2']) {
    await input.fill(value);await expect(apply).toBeDisabled();
  }
  await input.fill('166');
  await apply.click();
  await expect(page.locator('#edit-status')).toHaveText('Değişiklik oyun tarafından doğrulandı.');
  await page.getByRole('checkbox',{name:'CA/PA ve gizli özellikleri göster',exact:true}).check();
  const readout=page.locator('#player-profile .profile-stat').filter({hasText:'Mevcut yetenek'});
  await expect(readout).toContainText(String(preview.details[0].player.currentAbility));
  await page.getByRole('button',{name:'Geri al',exact:true}).click();
  await expect(page.locator('#edit-status')).toHaveText('Geri alma oyun tarafından doğrulandı.');
  const writes=await page.evaluate(()=>(window as any).panelRequests.filter((r:any)=>r.method==='gameEdits'&&r.params.action==='apply'));
  expect(writes).toHaveLength(1);
  expect(writes[0].params.request.field).toBe('currentAbility');
  expect(writes[0].params.request.expectedBefore).toEqual({unit:'ability',value:165});
  expect(writes[0].params.request.requestedAfter).toEqual({unit:'ability',value:166});
});

test('native finance editor keeps GBP per week distinct and exposes one LIFO undo', async ({page})=>{
  await editProfile(page);
  const select=page.getByRole('combobox',{name:'Düzenlenecek alan',exact:true});
  await select.selectOption('clubBalance');
  await page.getByRole('button',{name:'Düzenlemeyi hazırla',exact:true}).click();
  await page.getByRole('spinbutton',{name:'Kulüp bakiyesi (GBP)',exact:true}).fill('-250');
  await page.getByRole('button',{name:'Oyuna uygula',exact:true}).click();
  await expect(page.locator('#edit-status')).toHaveText('Değişiklik oyun tarafından doğrulandı.');
  await select.selectOption('clubWeeklyWageBudget');
  await page.getByRole('button',{name:'Düzenlemeyi hazırla',exact:true}).click();
  const input=page.getByRole('spinbutton',{name:'Haftalık maaş bütçesi (GBP / hafta)',exact:true});
  await expect(input).toHaveValue('2395158');
  await input.fill('-1');
  await expect(page.getByRole('button',{name:'Oyuna uygula',exact:true})).toBeDisabled();
  await input.fill('2147483648');
  await expect(page.getByRole('button',{name:'Oyuna uygula',exact:true})).toBeDisabled();
  await input.fill('2400000');
  await page.getByRole('button',{name:'Oyuna uygula',exact:true}).click();
  await expect(page.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(1);
  const writes=await page.evaluate(()=>(window as any).panelRequests.filter((r:any)=>r.method==='gameEdits'&&r.params.action==='apply'));
  expect(writes[0].params.request.requestedAfter).toEqual({unit:'moneyGbp',value:-250});
  expect(writes[1].params.request.requestedAfter).toEqual({unit:'weeklyWageGbp',value:2400000});
  await page.getByRole('button',{name:'Geri al',exact:true}).click();
  await expect(page.locator('#edit-status')).toHaveText('Geri alma oyun tarafından doğrulandı.');
  await expect(page.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(1);
});

test('native late inspection for a replaced field cannot enable a numeric apply', async ({page})=>{
  await editProfile(page);
  await page.evaluate(()=>(window as any).panelHoldEdits=true);
  await page.getByRole('button',{name:'Düzenlemeyi hazırla',exact:true}).click();
  await expect(page.getByRole('combobox',{name:'Düzenlenecek alan',exact:true})).toBeDisabled();
  await page.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).evaluate(select=>{
    (select as HTMLSelectElement).value='currentAbility';select.dispatchEvent(new Event('change',{bubbles:true}));
  });
  await page.evaluate(()=>{
    const target=window as any;
    const inspection=target.panelRequests.find((r:any)=>r.method==='gameEdits'&&r.params.action==='inspect');
    target.fmAssistant.receive({type:'reply',id:inspection.id,ok:true,result:{field:'keepHistoryAfterRetirement',unit:'boolean',playerId:1,playerName:'Stale fixture',value:true,canEdit:true,context:{careerId:null,sessionId:'12'.repeat(16),nativeContextId:'34'.repeat(32),captureRevision:'fixture:1',playerUid:1},message:'Old field response'}});
  });
  await expect(page.locator('#edit-form')).toBeHidden();
  await expect(page.getByText('Old field response',{exact:true})).toHaveCount(0);
  await expect(page.locator('#edit-apply')).toBeDisabled();
});
