import { expect, test, type Page } from '@playwright/test';
import state from '../fixtures/preview-state.json' with { type: 'json' };

// Synthetic IPC receipts exercise the desktop's interaction and pending-state
// rules. They do not establish a live writer, permission or game persistence.
async function host(page: Page, allowed: boolean) {
  await page.addInitScript(({ state, allowed }) => {
    const mock = { sequence: 0, applies: 0, undos: 0, inspections: [] as string[], holdInspect: false, rows: [] as Record<string, any>[], request: null as unknown, resolve: null as null | (() => void), resolveInspect: null as null | (() => void) };
    const values: Record<string, boolean | number> = { keepHistoryAfterRetirement: false, currentAbility: 165, potentialAbility: 170, conditionPercent: 87, clubBalance: 76068832, clubTransferBudget: 8590319, clubWeeklyWageBudget: 2395158 };
    const units: Record<string, string> = { keepHistoryAfterRetirement: 'boolean', currentAbility: 'ability', potentialAbility: 'ability', conditionPercent: 'conditionPercent', clubBalance: 'moneyGbp', clubTransferBudget: 'moneyGbp', clubWeeklyWageBudget: 'weeklyWageGbp' };
    const w = window as unknown as { isTauri: boolean; __editTest: typeof mock; __TAURI_INTERNALS__: { invoke: (name: string, args?: Record<string, unknown>) => Promise<unknown>; transformCallback: () => number; unregisterCallback: () => void } };
    w.isTauri = true; w.__editTest = mock;
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => 1, unregisterCallback: () => {},
      invoke: async (name, args) => {
        switch (name) {
          case 'dashboard': return { ...state.dashboards[0], source: 'live' };
          case 'list_players': return state.page;
          case 'list_shortlists': return state.shortlists;
          case 'get_player': return state.details.find(d => d.player.id === args?.id);
          case 'player_history': return { points: [], message: 'Synthetic UI fixture' };
          case 'conversation': return { scope:'synthetic-edit-ui',club:'KUTRA FC',source:'live',capturedAt:state.dashboards[0].capturedAt,model:null,messages:[],busy:false,live:'',activeTurnId:null,models:[],error:null };
          case 'plugin:event|listen': return 1;
          case 'plugin:event|unlisten': case 'frontend_ready': return;
          case 'game_edit_history': return mock.rows;
          case 'game_link_status': return { enabled: true, available: true, message: 'Synthetic connection fixture' };
          case 'live_game_status': return { state: 'runtimeReady',message:'Synthetic connection fixture',processId:999,busy:false,error:null,lastCapture:null };
          case 'inspect_game_edit': {
            const field=String(args?.field ?? 'keepHistoryAfterRetirement');mock.inspections.push(field);
            const result={ field,unit:units[field],playerId:args?.playerId,playerName:'Deniz Arslan',value:values[field],canEdit:allowed,context:{careerId:null,sessionId:'a'.repeat(32),nativeContextId:'b'.repeat(64),captureRevision:'synthetic:1',playerUid:args?.playerId,...(field.startsWith('club')?{clubId:7}:{})},message:allowed?'Oyun alanı kullanılabilir.':'Oyun bu değişikliğe izin vermiyor.' };
            if(mock.holdInspect)return new Promise(resolve=>{mock.resolveInspect=()=>resolve(result);});
            return result;
          }
          case 'apply_game_edit': {
            mock.applies++; mock.request=args?.request;
            return new Promise(resolve => { mock.resolve=()=>{
              const entry={operationId:String(++mock.sequence).padStart(32,'0'),request:args?.request,state:'confirmed',direction:'apply',undoOf:null};
              const change=args?.request as {field:string;requestedAfter:{value:boolean|number}};values[change.field]=change.requestedAfter.value;mock.rows.unshift(entry);resolve(entry);
            }; });
          }
          case 'undo_game_edit': {
            mock.undos++;
            const original=mock.rows.find(row=>row.operationId===args?.operationId) as {operationId:string;state:string;request:{field:string;expectedBefore:{value:boolean|number};requestedAfter:{value:boolean|number}}};
            const entry={operationId:String(++mock.sequence).padStart(32,'0'),request:{...original.request,expectedBefore:original.request.requestedAfter,requestedAfter:original.request.expectedBefore},state:'confirmed',direction:'undo',undoOf:args?.operationId};
            values[original.request.field]=original.request.expectedBefore.value;original.state='undone';mock.rows.unshift(entry);return entry;
          }
          default: throw new Error(`Unexpected synthetic edit UI command: ${name}`);
        }
      },
    };
  }, { state, allowed });
  await page.goto('/');
  await page.getByRole('button', {name:'Deniz Arslan ayrıntıları',exact:true}).click();
  return page.getByRole('region',{name:'Oyunda düzenle',exact:true});
}

test('game permission denial keeps the native edit control disabled', async ({page})=>{
  const editor=await host(page,false);
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  await expect(editor.getByRole('checkbox',{name:'Emeklilikten sonra oyuncu geçmişini sakla',exact:true})).toBeDisabled();
  await expect(editor.getByRole('button',{name:'Oyuna uygula',exact:true})).toBeDisabled();
  expect(await page.evaluate(()=> (window as unknown as {__editTest:{applies:number}}).__editTest.applies)).toBe(0);
});

test('desktop waits for a receipt, suppresses duplicate apply, and exposes verified undo', async ({page})=>{
  const editor=await host(page,true);
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  await editor.getByRole('checkbox',{name:'Emeklilikten sonra oyuncu geçmişini sakla',exact:true}).check();
  const apply=editor.getByRole('button',{name:'Oyuna uygula',exact:true});
  await apply.evaluate(button=>{(button as HTMLButtonElement).click();(button as HTMLButtonElement).click();});
  await expect(apply).toBeDisabled();
  await expect(editor.getByText('Değişiklik oyunda doğrulandı ve günlüğe kaydedildi.',{exact:true})).toHaveCount(0);
  expect(await page.evaluate(()=> (window as unknown as {__editTest:{applies:number}}).__editTest.applies)).toBe(1);
  await page.evaluate(()=> (window as unknown as {__editTest:{resolve:()=>void}}).__editTest.resolve());
  await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toBeVisible();
  await editor.getByRole('button',{name:'Geri al',exact:true}).click();
  await expect(editor.getByText('Önceki değer oyunda geri yüklendi ve doğrulandı.',{exact:true})).toBeVisible();
  expect(await page.evaluate(()=> (window as unknown as {__editTest:{undos:number}}).__editTest.undos)).toBe(1);
  await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(0);
});

test('numeric ability edits require whole in-range values and one explicit apply', async ({page})=>{
  const editor=await host(page,true);
  await editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).selectOption('currentAbility');
  expect(await page.evaluate(()=>(window as any).__editTest.inspections)).toEqual([]);
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  const input=editor.getByRole('spinbutton',{name:'Mevcut yetenek (CA)',exact:true});
  await expect(input).toHaveValue('165');
  const apply=editor.getByRole('button',{name:'Oyuna uygula',exact:true});
  for(const value of ['', '0', '201', '166.5', '1e2']) {
    await input.fill(value);await expect(apply).toBeDisabled();
  }
  expect(await page.evaluate(()=>(window as any).__editTest.applies)).toBe(0);
  await input.fill('166');
  await apply.evaluate(button=>{(button as HTMLButtonElement).click();(button as HTMLButtonElement).click();});
  expect(await page.evaluate(()=>(window as any).__editTest.applies)).toBe(1);
  const request=await page.evaluate(()=>(window as any).__editTest.request);
  expect(request.field).toBe('currentAbility');
  expect(request.expectedBefore).toEqual({unit:'ability',value:165});
  expect(request.requestedAfter).toEqual({unit:'ability',value:166});
  await expect(editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true})).toBeDisabled();
  await page.evaluate(()=>(window as any).__editTest.resolve());
  await editor.getByRole('button',{name:'Geri al',exact:true}).click();
  await expect(editor).toContainText('Önceki değer oyunda geri yüklendi ve doğrulandı.');
});

test('money editors keep exact GBP integers and a distinct weekly wage unit', async ({page})=>{
  const editor=await host(page,true);
  const field=editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true});
  await field.selectOption('clubBalance');
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  await editor.getByRole('spinbutton',{name:'Kulüp bakiyesi (GBP)',exact:true}).fill('-250');
  await editor.getByRole('button',{name:'Oyuna uygula',exact:true}).click();
  expect((await page.evaluate(()=>(window as any).__editTest.request)).requestedAfter).toEqual({unit:'moneyGbp',value:-250});
  await page.evaluate(()=>(window as any).__editTest.resolve());
  await field.selectOption('clubWeeklyWageBudget');
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  const input=editor.getByRole('spinbutton',{name:'Haftalık maaş bütçesi (GBP / hafta)',exact:true});
  await expect(input).toHaveValue('2395158');
  await input.fill('2147483648');
  await expect(editor.getByRole('button',{name:'Oyuna uygula',exact:true})).toBeDisabled();
  await input.fill('2400000');
  await editor.getByRole('button',{name:'Oyuna uygula',exact:true}).click();
  const request=await page.evaluate(()=>(window as any).__editTest.request);
  expect(request.requestedAfter).toEqual({unit:'weeklyWageGbp',value:2400000});
  await page.evaluate(()=>(window as any).__editTest.resolve());
  await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(1);
  await editor.getByRole('button',{name:'Geri al',exact:true}).click();
  await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(1);
});

test('transfer budget rejects values the game would display as zero', async ({page})=>{
  const editor=await host(page,true);
  await editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).selectOption('clubTransferBudget');
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  const input=editor.getByRole('spinbutton',{name:'Transfer bütçesi (GBP)',exact:true});
  const apply=editor.getByRole('button',{name:'Oyuna uygula',exact:true});
  for(const value of ['1','499']) {await input.fill(value);await expect(apply).toBeDisabled();}
  await expect(editor).toContainText('0 veya en az 500 GBP');
  for(const value of ['0','500']) {await input.fill(value);await expect(apply).toBeEnabled();}
  expect(await page.evaluate(()=>(window as any).__editTest.applies)).toBe(0);
});

test('the final undo remains visible after editing and undoing six different fields', async ({page})=>{
  const editor=await host(page,true);
  for(const [field,value] of [['currentAbility','164'],['potentialAbility','171'],['conditionPercent','88'],['clubBalance','76068833'],['clubTransferBudget','8590320'],['clubWeeklyWageBudget','2395159']]) {
    await editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).selectOption(field);
    await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
    await editor.getByRole('spinbutton').fill(value);
    await editor.getByRole('button',{name:'Oyuna uygula',exact:true}).click();
    await page.evaluate(()=>(window as any).__editTest.resolve());
    await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(1);
  }
  for(let index=0;index<6;index++) {
    await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(1);
    await editor.getByRole('button',{name:'Geri al',exact:true}).click();
  }
  await expect(editor.getByRole('button',{name:'Geri al',exact:true})).toHaveCount(0);
  expect(await page.evaluate(()=>(window as any).__editTest.undos)).toBe(6);
});

test('a late preparation cannot authorize another selected field', async ({page})=>{
  const editor=await host(page,true);
  await page.evaluate(()=>(window as any).__editTest.holdInspect=true);
  await editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).selectOption('currentAbility');
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  await expect(editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true})).toBeDisabled();
  await editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true}).evaluate(select=>{
    (select as HTMLSelectElement).value='potentialAbility';select.dispatchEvent(new Event('change',{bubbles:true}));
  });
  await page.evaluate(()=>(window as any).__editTest.resolveInspect());
  await expect(editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true})).toHaveValue('potentialAbility');
  await expect(editor.getByRole('spinbutton')).toHaveCount(0);
  expect(await page.evaluate(()=>(window as any).__editTest.applies)).toBe(0);
});

test('club finance entry reads a roster anchor only on click and prepares the selected field', async ({page})=>{
  await host(page,true);
  await page.getByRole('button',{name:'Profili kapat',exact:true}).click();
  await page.getByRole('button',{name:'Veri & bağlantı',exact:true}).click();
  const finance=page.getByRole('region',{name:'Kulüp finansı',exact:true});
  await finance.getByRole('button',{name:'Maliyeyi düzenle',exact:true}).click();
  const editor=finance.getByRole('region',{name:'Maliyeyi düzenle',exact:true});
  await expect(editor.getByRole('combobox',{name:'Düzenlenecek alan',exact:true})).toHaveValue('clubBalance');
  expect(await page.evaluate(()=>(window as any).__editTest.inspections)).toEqual([]);
  await editor.getByRole('button',{name:'Düzenlemeyi hazırla'}).click();
  await expect(editor.getByRole('spinbutton',{name:'Kulüp bakiyesi (GBP)',exact:true})).toHaveValue('76068832');
  expect(await page.evaluate(()=>(window as any).__editTest.applies)).toBe(0);
});
