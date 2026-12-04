import { useEffect, useId, useRef, useState } from 'react';
import { api, native } from '../api';
import type { GameEditEntry, GameEditField, GameEditPreview, GameEditUnit, Source } from '../types';

const fields: Record<GameEditField, { label: string; unit: GameEditUnit; min: number; max: number }> = {
  keepHistoryAfterRetirement: { label: 'Emeklilikten sonra oyuncu geçmişini sakla', unit: 'boolean', min: 0, max: 1 },
  currentAbility: { label: 'Mevcut yetenek (CA)', unit: 'ability', min: 1, max: 200 },
  potentialAbility: { label: 'Potansiyel yetenek (PA)', unit: 'ability', min: 1, max: 200 },
  conditionPercent: { label: 'Kondisyon (%)', unit: 'conditionPercent', min: 1, max: 100 },
  clubBalance: { label: 'Kulüp bakiyesi (GBP)', unit: 'moneyGbp', min: -2147483648, max: 2147483647 },
  clubTransferBudget: { label: 'Transfer bütçesi (GBP)', unit: 'moneyGbp', min: 0, max: 2147483647 },
  clubWeeklyWageBudget: { label: 'Haftalık maaş bütçesi (GBP / hafta)', unit: 'weeklyWageGbp', min: 0, max: 2147483647 },
};
const allFields = Object.keys(fields) as GameEditField[];
const stateText: Record<GameEditEntry['state'], string> = {
  pending: 'Sonuç bekleniyor', confirmed: 'Oyunda doğrulandı', indeterminate: 'Sonuç belirsiz', rejected: 'Uygulanmadı', undone: 'Geri alındı',
};
function valueText(value: boolean | number, unit: GameEditUnit) {
  if (typeof value === 'boolean') return value ? 'Açık' : 'Kapalı';
  const amount = new Intl.NumberFormat('tr-TR', { maximumFractionDigits: 0 }).format(value);
  if (unit === 'conditionPercent') return `%${amount}`;
  if (unit === 'moneyGbp') return `${amount} GBP`;
  if (unit === 'weeklyWageGbp') return `${amount} GBP / hafta`;
  return amount;
}
function requestedValue(field: GameEditField, input: boolean | string): boolean | number | null {
  if (fields[field].unit === 'boolean') return typeof input === 'boolean' ? input : null;
  if (typeof input !== 'string' || !/^-?\d+$/.test(input)) return null;
  const value = Number(input);
  return Number.isSafeInteger(value) && value >= fields[field].min && value <= fields[field].max && (field !== 'clubTransferBudget' || value === 0 || value >= 500) ? value : null;
}

export default function GameEditsPanel({ playerId, source, initialField = 'keepHistoryAfterRetirement', availableFields = allFields, heading = 'Oyunda düzenle' }: {
  playerId: number; source: Source; initialField?: GameEditField; availableFields?: GameEditField[]; heading?: string;
}) {
  const headingId = useId();
  const [field, setField] = useState<GameEditField>(initialField);
  const [preview, setPreview] = useState<GameEditPreview | null>(null);
  const [requested, setRequested] = useState<boolean | string>(false);
  const [entries, setEntries] = useState<GameEditEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const generation = useRef(0);
  const inFlight = useRef(false);
  useEffect(() => {
    const current = ++generation.current;
    setPreview(null); setRequested(false); setMessage(''); setError(''); setEntries([]); setBusy(false);
    if (native && source === 'live') {
      void api.gameEditHistory(playerId).then(rows => { if (generation.current === current) setEntries(rows); })
        .catch(e => { if (generation.current === current) setError(String(e)); });
    }
    return () => { generation.current++; };
  }, [playerId, source, field]);
  if (!native || source !== 'live') return null;
  const definition = fields[field];
  const next = requestedValue(field, requested);
  const money = definition.unit === 'moneyGbp' || definition.unit === 'weeklyWageGbp';
  const undoCandidate = entries.some(entry => entry.state === 'pending' || entry.state === 'indeterminate') ? null
    : entries.find(entry => entry.direction === 'apply' && entry.state === 'confirmed');
  const visibleEntries = entries.slice(0,10);
  if (undoCandidate && !visibleEntries.some(entry => entry.operationId === undoCandidate.operationId)) visibleEntries.push(undoCandidate);

  async function refreshHistory(current: number) {
    try {
      const rows = await api.gameEditHistory(playerId);
      if (generation.current === current) setEntries(rows);
    } catch {
      if (generation.current === current) setError('İşlem sonucu kaydedildi; geçmiş ekranı yenilenemedi.');
    }
  }
  async function prepare() {
    if (inFlight.current) return;
    inFlight.current = true;
    const current = ++generation.current;
    const selectedField = field;
    setBusy(true); setError(''); setMessage(''); setPreview(null);
    try {
      const result = await api.inspectGameEdit(playerId, selectedField);
      if (generation.current !== current) return;
      if (result.field !== selectedField || result.playerId !== playerId || result.context.playerUid !== playerId
        || result.unit !== fields[selectedField].unit
        || (result.unit === 'boolean' ? typeof result.value !== 'boolean' : typeof result.value !== 'number' || !Number.isSafeInteger(result.value))) {
        throw new Error('Hazırlık sonucu seçili alan ve oyuncuyla eşleşmiyor. Yeniden hazırla.');
      }
      setPreview(result); setRequested(typeof result.value === 'boolean' ? result.value : String(result.value)); setMessage(result.message);
      await refreshHistory(current);
    } catch (e) { if (generation.current === current) setError(String(e)); }
    finally { inFlight.current = false; if (generation.current === current) setBusy(false); }
  }
  async function apply() {
    if (inFlight.current || !preview || preview.field !== field || !preview.canEdit || next === null || next === preview.value) return;
    inFlight.current = true;
    const current = ++generation.current;
    setBusy(true); setError(''); setMessage('Oyundaki sonuç doğrulanıyor…');
    try {
      const entry = await api.applyGameEdit({ context: preview.context, field,
        expectedBefore: { unit: preview.unit, value: preview.value }, requestedAfter: { unit: preview.unit, value: next } });
      if (generation.current !== current) return;
      setPreview(null);
      setMessage(entry.state === 'confirmed' ? 'Değişiklik oyunda doğrulandı ve günlüğe kaydedildi.' : stateText[entry.state]);
      await refreshHistory(current);
    } catch (e) {
      if (generation.current === current) { setPreview(null); setError(String(e)); setMessage(''); await refreshHistory(current); }
    } finally { inFlight.current = false; if (generation.current === current) setBusy(false); }
  }
  async function undo(operationId: string) {
    if (inFlight.current) return;
    inFlight.current = true;
    const current = ++generation.current;
    setBusy(true); setError(''); setPreview(null); setMessage('Geri alma oyunda doğrulanıyor…');
    try {
      const entry = await api.undoGameEdit(operationId);
      if (generation.current !== current) return;
      setMessage(entry.state === 'confirmed' ? 'Önceki değer oyunda geri yüklendi ve doğrulandı.' : stateText[entry.state]);
      await refreshHistory(current);
    } catch (e) {
      if (generation.current === current) { setError(String(e)); setMessage(''); await refreshHistory(current); }
    } finally { inFlight.current = false; if (generation.current === current) setBusy(false); }
  }
  return <section className="game-edit-panel" aria-labelledby={headingId} aria-busy={busy}>
    <h3 id={headingId}>{heading}</h3>
    <label className="small">Düzenlenecek alan <select aria-label="Düzenlenecek alan" value={field} disabled={busy} onChange={event => {
      const selectedField = event.target.value as GameEditField;
      if (availableFields.includes(selectedField)) { generation.current++; setPreview(null); setField(selectedField); }
    }}>{availableFields.map(key => <option key={key} value={key}>{fields[key].label}</option>)}</select></label>
    <p className="small muted">Önce güncel değeri oku, sonra yeni değeri önizleyip uygula. Alan seçmek oyuna değişiklik göndermez.</p>
    {money ? <p className="small muted">Tutarları GBP (sterlin) olarak gir. Maaş bütçesi haftalıktır; ₺ gösteriminden veya aylık giderden dönüştürülmez.</p> : null}
    <button className="button secondary" disabled={busy} onClick={() => { void prepare(); }}>{busy ? 'Oyun kontrol ediliyor…' : 'Düzenlemeyi hazırla'}</button>
    {preview ? <div className="game-edit-preview">{definition.unit === 'boolean'
      ? <label className="check-filter"><input type="checkbox" checked={requested === true} disabled={busy || !preview.canEdit} onChange={e => setRequested(e.target.checked)} />{definition.label}</label>
      : <label className="small">{definition.label}<input aria-label={definition.label} type="number" inputMode="numeric" step="1" min={definition.min} max={definition.max} value={typeof requested === 'string' ? requested : ''} disabled={busy || !preview.canEdit} onChange={e => setRequested(e.target.value)} /></label>}
      <p>Mevcut: <strong>{valueText(preview.value, preview.unit)}</strong> → Yeni: <strong>{next === null ? 'Geçerli bir tam sayı gir' : valueText(next, preview.unit)}</strong></p>
      {next === null ? <p className="small" role="status">{field === 'clubTransferBudget' ? '0 veya en az 500 GBP gir; oyun 1–499 GBP değerlerini sıfır gösterir.' : `${definition.min.toLocaleString('tr-TR')}–${definition.max.toLocaleString('tr-TR')} aralığında bir tam sayı gir.`}</p> : null}
      <button className="button primary" disabled={busy || !preview.canEdit || next === null || next === preview.value} onClick={() => { void apply(); }}>Oyuna uygula</button></div> : null}
    {message ? <p className="small" role="status">{message}</p> : null}
    {error ? <p className="scout-error" role="alert">{error}</p> : null}
    <p className="small muted">Uygula ve Geri al açık oyunu değiştirir. Kalıcı olması için oyunun kendi Kaydet seçeneğini kullan. Değişiklikler aynı bağlantı ve kadro alımı içinde sondan başa geri alınır; yeni kadro alımı eski geri alma kapsamını kapatır. Kadro özetleri son alımı göstermeye devam eder.</p>
    {entries.length ? <div className="game-edit-history"><h4>Değişiklik geçmişi</h4>{visibleEntries.map(entry => <div className="game-edit-entry" key={entry.operationId}>
      <p><strong>{entry.direction === 'undo' ? 'Geri alma · ' : ''}{fields[entry.request.field]?.label ?? 'Oyun düzenlemesi'}</strong><br />{valueText(entry.request.expectedBefore.value, entry.request.expectedBefore.unit)} → {valueText(entry.request.requestedAfter.value, entry.request.requestedAfter.unit)} · {stateText[entry.state]}</p>
      {entry.operationId === undoCandidate?.operationId ? <button className="button secondary" disabled={busy} onClick={() => { void undo(entry.operationId); }}>Geri al</button> : null}
    </div>)}</div> : null}
  </section>;
}
