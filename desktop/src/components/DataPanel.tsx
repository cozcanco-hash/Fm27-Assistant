import { CheckCircle2, Database, Download, FileJson, FolderInput, FlaskConical, LockKeyhole, Monitor, RefreshCw } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { api, native } from '../api';
import { gameDateText } from '../types';
import { captureTimeText, sourceLabels } from '../source';
import type { Dashboard, GameLinkStatus, LiveGameStatus } from '../types';
import GameEditsPanel from './GameEditsPanel';

export default function DataPanel({ dashboard, onImport, onDemo, onCaptured, busy }: { dashboard: Dashboard; onImport: () => void; onDemo: () => void; onCaptured: (next: Dashboard) => void; busy: boolean }) {
  const source = sourceLabels[dashboard.source];
  const [link, setLink] = useState<GameLinkStatus | null>(null);
  const [linkBusy, setLinkBusy] = useState(false);
  const [linkError, setLinkError] = useState('');
  const [game, setGame] = useState<LiveGameStatus | null>(null);
  const [gameBusy, setGameBusy] = useState(false);
  const [gameError, setGameError] = useState('');
  const [exportBusy, setExportBusy] = useState(false);
  const [exportMessage, setExportMessage] = useState('');
  const [exportError, setExportError] = useState('');
  const [financeAnchor, setFinanceAnchor] = useState<number | null>(null);
  const [financeBusy, setFinanceBusy] = useState(false);
  const [financeError, setFinanceError] = useState('');
  const financeGeneration = useRef(0);
  const financeInFlight = useRef(false);
  useEffect(() => {
    financeGeneration.current++; setFinanceAnchor(null); setFinanceError('');
  }, [dashboard.capturedAt, dashboard.source, dashboard.finances?.clubId]);
  useEffect(() => { let active = true; void api.gameLink().then(s => { if (active) setLink(s); }).catch(e => { if (active) setLinkError(String(e)); }); return () => { active = false; }; }, []);
  useEffect(() => {
    let active = true;
    const update = () => { void api.liveGameStatus().then(s => { if (active) setGame(s); }).catch(e => { if (active) setGameError(String(e)); }); };
    update(); const timer = setInterval(update, 2000);
    return () => { active = false; clearInterval(timer); };
  }, []);
  async function gameAction(action: 'prepare' | 'launch' | 'capture') {
    setGameBusy(true); setGameError('');
    try {
      if (action === 'capture') onCaptured(await api.captureLiveRoster());
      else setGame(await (action === 'prepare' ? api.prepareLiveGame() : api.launchLiveGame()));
      setGame(await api.liveGameStatus());
    } catch (e) { setGameError(String(e)); }
    finally { setGameBusy(false); }
  }
  async function toggleLink() {
    setLinkBusy(true); setLinkError('');
    try { setLink(await api.setGameLink(!link?.available)); }
    catch (e) { setLinkError(String(e)); }
    finally { setLinkBusy(false); }
  }
  async function exportCsv() {
    setExportBusy(true); setExportMessage(''); setExportError('');
    try { setExportMessage(`İndirilenler’e kaydedildi: ${await api.exportRosterCsv()}`); }
    catch (e) { setExportError(String(e)); }
    finally { setExportBusy(false); }
  }
  async function openFinanceEditor() {
    if (financeInFlight.current || !native || dashboard.source !== 'live') return;
    financeInFlight.current = true;
    const current = ++financeGeneration.current;
    setFinanceBusy(true); setFinanceError('');
    try {
      const page = await api.players({ limit: 1 });
      if (financeGeneration.current !== current) return;
      const player = page.players[0];
      if (!player) throw new Error('Maliyeyi düzenlemeden önce FM27’den güncel kadroyu al.');
      setFinanceAnchor(player.id);
    } catch (error) { if (financeGeneration.current === current) setFinanceError(String(error)); }
    finally { financeInFlight.current = false; setFinanceBusy(false); }
  }
  return <div className="data-grid"><section className="panel data-panel"><div className="panel-heading"><div><span className="eyebrow">ÇALIŞMA ALANIN</span><h2>Verinin kaynağını bil.</h2></div><Database size={21} className="lime" /></div>
    <div className="source-card"><span className="source-icon">{dashboard.source === 'demo' ? <FlaskConical size={27} /> : <Database size={27} />}</span><div><strong>{source.name}</strong><p>{dashboard.club} · {dashboard.playerCount} oyuncu · {dashboard.season}</p><span className="source-badge">{source.badge}</span></div></div>
    <dl className="data-details"><div><dt>{dashboard.source === 'live' ? 'Son kadro alımı' : 'Kaynak tarihi'}</dt><dd><time dateTime={dashboard.capturedAt}>{captureTimeText(dashboard.capturedAt)}</time></dd></div><div><dt>Oyun tarihi</dt><dd>{dashboard.gameDate ? gameDateText(dashboard.gameDate) : 'Bilinmiyor'}</dd></div><div><dt>Anlık oyun bağlantısı</dt><dd>{game?.state === 'runtimeReady' ? 'FM27 bağlı' : game?.state === 'disconnected' ? 'Bağlantı kesildi' : game ? 'FM27 bekleniyor' : 'Bağlantı durumu doğrulanmadı'}</dd></div><div><dt>Veri saklama</dt><dd>{native ? 'Mac’inde, yerel SQLite' : 'Tarayıcı önizlemesi'}</dd></div><div><dt>Özellik ölçeği</dt><dd>1–20 · Yetenek 1–200</dd></div></dl>
    <div className="data-actions"><button className="button primary" onClick={onImport} disabled={busy || exportBusy || !native}><FolderInput size={16} />Kadro içe aktar</button><button className="button secondary" onClick={() => { void exportCsv(); }} disabled={busy || gameBusy || game?.busy || exportBusy || !native}><Download size={16} />{exportBusy ? 'CSV kaydediliyor…' : 'CSV olarak kaydet'}</button><button className="button secondary" onClick={onDemo} disabled={busy || exportBusy}><RefreshCw size={16} />Örnek kadroyu yükle</button></div>
    {exportMessage ? <p className="small muted export-result" role="status">{exportMessage}</p> : null}{exportError ? <p className="inline-error export-result" role="alert">{exportError}</p> : null}
    <section className="finance-readout" aria-labelledby="finances-heading"><h3 id="finances-heading">Kulüp finansı</h3><dl className="data-facts finance-facts"><div><dt>Bakiye</dt><dd>{dashboard.finances?.balanceDisplay ?? 'Bilinmiyor'}</dd></div><div><dt>Transfer bütçesi</dt><dd>{dashboard.finances?.transferBudgetDisplay ?? 'Bilinmiyor'}</dd></div><div><dt>Toplam borç</dt><dd>{dashboard.finances?.totalDebtDisplay ?? 'Bilinmiyor'}</dd></div><div><dt>Kalan ücret bütçesi</dt><dd>{dashboard.finances?.remainingWageBudgetDisplay ?? 'Bilinmiyor'}</dd></div><div><dt>Mevcut ücret gideri</dt><dd>{dashboard.finances?.currentWageSpendingDisplay ?? 'Bilinmiyor'}</dd></div></dl><p className="small muted">Bu özet son kadro alımına aittir. Düzenleme ekranı güncel tutarı ayrıca oyundan okur; bilinmeyen tutarlar sıfır sayılmaz.</p>
      {native && dashboard.source === 'live' ? <><button className="button secondary" disabled={busy || gameBusy || financeBusy || game?.busy || game?.state !== 'runtimeReady'} onClick={() => { void openFinanceEditor(); }}>{financeBusy ? 'Maliye hazırlanıyor…' : 'Maliyeyi düzenle'}</button>
        {financeError ? <p className="inline-error" role="alert">{financeError}</p> : null}
        {financeAnchor !== null ? <GameEditsPanel key={`${dashboard.capturedAt}:${financeAnchor}`} playerId={financeAnchor} source={dashboard.source} initialField="clubBalance" availableFields={['clubBalance','clubTransferBudget','clubWeeklyWageBudget']} heading="Maliyeyi düzenle" /> : null}</> : null}
    </section>
  </section><section className="panel data-panel"><div className="panel-heading"><div><span className="eyebrow">KADRO ÇALIŞMA ALANI</span><h2>Kadronu birlikte inceleyelim.</h2></div><Monitor size={21} className="muted" /></div>
    <div className="method-card" data-testid="live-game-connection"><strong>FM27 Steam bağlantısı</strong><p>{game?.message ?? 'SIP açıkken FM27’den ana takım kadronu al. İlk bağlantı için oyunu Asistan üzerinden aç.'}</p>
      {!game || game.state === 'disconnected' || game.state === 'stopped' ? <button className="button primary" onClick={() => { void gameAction('prepare'); }} disabled={!native || busy || gameBusy}>{gameBusy ? 'Bağlantı hazırlanıyor…' : 'FM27 bağlantısını hazırla'}</button> : null}
      {game?.state === 'waiting' ? <><p>Oyunun açıksa ilerlemeni kaydedip kapat. Sonra buradan aç ve oyunda Kadro listesini görüntüle.</p><button className="button primary" onClick={() => { void gameAction('launch'); }} disabled={!native || busy || gameBusy}>{gameBusy ? 'FM27 açılıyor…' : 'FM27’yi Asistan ile aç'}</button></> : null}
      {game?.state === 'connectorLoaded' ? <p>Oyun hazırlanıyor…</p> : null}
      {game?.state === 'runtimeReady' ? <><p>Oyunda Kadro ekranını açıp kadroyu al. Oyuncu listesini kaydırman gerekmez. Oyun içi paneli üst menüdeki Asistan’dan veya ⌘⌥A ile açabilirsin.</p><button className="button primary" onClick={() => { void gameAction('capture'); }} disabled={!native || busy || gameBusy || game.busy}><RefreshCw size={16} />{gameBusy || game.busy ? 'Kadro alınıyor…' : 'FM27’den kadroyu al'}</button></> : null}
      {game?.lastCapture ? <p>Son alım: {game.lastCapture.playerCount} oyuncu · {captureTimeText(game.lastCapture.capturedAt)}.</p> : null}
      <p>Alınamayan yaş, ayak, süre, sakatlık ve özellikler “Bilinmiyor” gösterilir. Yeterli özellik bulunmadan rol puanı veya otomatik ilk 11 üretilmez.</p>
      {game?.lastCapture?.careerId === null ? <p>Kariyer kimliği henüz okunmadığı için bu alım önceki kariyerlerle birleştirilmez.</p> : null}
      {gameError || game?.error ? <p className="inline-error" role="alert">{gameError || game?.error}</p> : null}
    </div>
    <div className="feature-item"><CheckCircle2 /><div><h3>Kadro ve rol analizi</h3><p>Üç dizilişi karşılaştır, oyuncu özelliklerini ve rol eşleşmelerini incele.</p></div></div>
    <div className="feature-item"><FileJson /><div><h3>Kendi kadro dosyan</h3><p>Uygulamanın JSON şemasında hazırlanmış bir kadroyu içe aktarabilirsin. En fazla 4 MB / 5.000 oyuncu. Bu dosya FM kayıt dosyası değildir.</p></div></div>
    <div className="feature-item"><CheckCircle2 /><div><h3>Gelişim ve takip listeleri</h3><p>Gelişim takibi için aynı kariyer kimliği ve oyun tarihi bulunmalı. Son 24 oyun tarihi saklanır. CA/PA ve gizli özellikler alınan veride yoksa bilinmiyor gösterilir.</p></div></div>
    <div className="method-card"><strong>Oyun içi sohbet paneli</strong><p>{link ? (link.available ? 'Yerel sohbet bağlantısı açık.' : link.message) : 'Sohbet bağlantısı kontrol ediliyor…'}</p><button className="button secondary" onClick={() => { void toggleLink(); }} disabled={!native || linkBusy}>{linkBusy ? 'Sohbet bağlantısı hazırlanıyor…' : link?.enabled ? (link.available ? 'Sohbet bağlantısını kapat' : 'Sohbet bağlantısını yeniden aç') : 'Sohbet bağlantısını aç'}</button>{link?.available ? <p>Bu bağlantı, kadronun oyundan alındığını göstermez. Mac’te pencereyi kapattığında asistan arka planda çalışır. Dock’tan tekrar açabilirsin. Tamamen çıkmak için uygulama menüsünden Çık’ı seç.</p> : null}{linkError ? <p className="inline-error" role="alert">{linkError}</p> : null}</div>
    <div className="feature-item"><LockKeyhole /><div><h3>Hesap bilgilerin CLI’da kalır</h3><p>ChatGPT girişini resmi Codex CLI yönetir. Uygulama API anahtarı istemez ve oyun dosyalarını değiştirmez.</p></div></div>
    <div className="method-card"><strong>Puanları nasıl okumalıyım?</strong><p>Rol uyumu, bilinen özelliklerin ağırlıklı ortalamasıdır. Gerekli verinin en az %70’i yoksa puan üretilmez. İlk 11 seçiminde mevki, sakatlık ve kondisyon ayrıca değerlendirilir. FM maç motorunun resmi formülü kullanılmaz.</p></div>
  </section></div>;
}
