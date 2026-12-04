import { useEffect, useRef, useState } from 'react';
import { Activity, Bookmark, ShieldCheck, X } from 'lucide-react';
import { ageText, ATTRIBUTE_LABELS, conditionText, footText, HIDDEN_LABELS, initials, injuryText, minutesText, POSITION_LABELS, scoreText } from '../types';
import type { PlayerDetail, Shortlist, Source } from '../types';
import { native } from '../api';
import { sourceLabels } from '../source';
import HistoryPanel from './HistoryPanel';
import GameEditsPanel from './GameEditsPanel';

interface Props { detail: PlayerDetail | null; onClose: () => void; lists: Shortlist[]; listId: number | null; onList: (id: number) => void; onShortlist: (id: number) => void; listBusy: boolean; source: Source; revision: number }
const groups = [
  { name: 'Teknik', keys: ['corners', 'crossing', 'dribbling', 'finishing', 'firstTouch', 'freeKickTaking', 'heading', 'longShots', 'longThrows', 'marking', 'passing', 'penaltyTaking', 'tackling', 'technique'] },
  { name: 'Zihinsel', keys: ['aggression', 'anticipation', 'bravery', 'composure', 'concentration', 'decisions', 'determination', 'flair', 'leadership', 'offTheBall', 'positioning', 'teamwork', 'vision', 'workRate'] },
  { name: 'Fiziksel', keys: ['acceleration', 'agility', 'balance', 'jumpingReach', 'naturalFitness', 'pace', 'stamina', 'strength', 'leftFoot', 'rightFoot'] },
];
const goalkeeping = { name: 'Kalecilik', keys: ['aerialReach', 'commandOfArea', 'communication', 'eccentricity', 'handling', 'kicking', 'oneOnOnes', 'reflexes', 'rushingOut', 'tendencyToPunch', 'throwing'] };

export default function PlayerDrawer({ detail, onClose, lists, listId, onList, onShortlist, listBusy, source, revision }: Props) {
  const panel = useRef<HTMLElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  const [showHidden, setShowHidden] = useState(false);
  useEffect(() => setShowHidden(false), [detail?.player.id]);
  useEffect(() => {
    if (!detail) return;
    const previous = document.activeElement as HTMLElement | null;
    close.current?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
      if (e.key === 'Tab') {
        const elements = panel.current?.querySelectorAll<HTMLElement>('button, [href], input, select, [tabindex="0"]');
        if (!elements?.length) return;
        const first = elements[0], last = elements[elements.length - 1];
        if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
        if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
      }
    };
    document.addEventListener('keydown', key);
    return () => { document.removeEventListener('keydown', key); previous?.focus(); };
  }, [detail, onClose]);
  if (!detail) return null;
  const { player, roles } = detail;
  const list = lists.find(l => l.id === listId);
  const saved = list?.entries.some(e => e.playerId === player.id && e.available) ?? false;
  const actualGroups = player.positions.includes('GK') || goalkeeping.keys.some(key => player.attributes[key] != null) ? [...groups, goalkeeping] : groups;
  return <div className="drawer-backdrop" onClick={onClose}><aside className="player-drawer" ref={panel} role="dialog" aria-modal="true" aria-labelledby="player-heading" onClick={e => e.stopPropagation()}>
    <div className="drawer-top"><span className="eyebrow">OYUNCU PROFİLİ</span><button ref={close} className="icon-button" onClick={onClose} aria-label="Profili kapat"><X size={20} /></button></div>
    <div className="profile-identity"><span className={`avatar avatar-large avatar-${player.id % 5}`}>{initials(player.name)}</span><div><h2 id="player-heading">{player.name}</h2><p>{ageText(player.age)} <span>·</span> {player.positions.map(p => POSITION_LABELS[p]).join(' / ')} <span>·</span> {footText(player.foot)}</p><p>Sakatlık durumu: {injuryText(player.injured)}</p></div></div>
    <div className="profile-stats"><div><Activity size={15} /><span>Kondisyon</span><strong>{conditionText(player.condition)}</strong></div><div><ShieldCheck size={15} /><span>Form</span><strong>{player.form?.toFixed(2) ?? 'Bilinmiyor'}</strong></div><div><span>Moral</span><strong>{player.morale == null ? 'Bilinmiyor' : `${player.morale}/20`}</strong></div><div><span>Süre</span><strong>{minutesText(player.minutes)}</strong></div></div>
    <section className="contract-readout" aria-labelledby="contract-heading"><h3 id="contract-heading">Sözleşme</h3><dl className="data-facts contract-facts"><div><dt>Ücret</dt><dd>{player.contract?.wageDisplay ?? 'Bilinmiyor'}</dd></div><div><dt>Sözleşme bitişi</dt><dd>{player.contract?.endDateDisplay ?? 'Bilinmiyor'}</dd></div><div><dt>Kalan süre</dt><dd>{player.contract?.timeRemainingDisplay ?? 'Bilinmiyor'}</dd></div></dl></section>
    <div className="profile-shortlist"><select aria-label="Profil takip listesi" value={listId ?? ''} onChange={e => onList(Number(e.target.value))}>{lists.map(l => <option key={l.id} value={l.id}>{l.name}</option>)}</select><button className="button secondary" aria-pressed={saved} disabled={!native || listBusy || !list} onClick={() => onShortlist(player.id)}><Bookmark size={14} fill={saved ? 'currentColor' : 'none'} />{saved ? 'Listeden çıkar' : 'Listeye ekle'}</button></div>
    <section className="hidden-profile"><label className="check-filter"><input type="checkbox" checked={showHidden} onChange={e => setShowHidden(e.target.checked)} />CA/PA ve gizli özellikleri göster</label>{showHidden ? <><div className="ability-grid"><div><span>Mevcut yetenek (CA)</span><strong>{player.currentAbility ?? 'Bilinmiyor'}<small> / 200</small></strong></div><div><span>Potansiyel yetenek (PA)</span><strong>{player.potentialAbility ?? 'Bilinmiyor'}<small> / 200</small></strong></div></div><p className="small muted">PA gelişimin üst sınırıdır; ulaşılacak düzeyi garanti etmez. {sourceLabels[source].hiddenDetail}</p><div className="hidden-grid">{Object.entries(HIDDEN_LABELS).map(([key, label]) => <div className="attribute" key={key}><span>{label}</span><strong>{player.hiddenAttributes?.[key] ?? 'Bilinmiyor'}</strong></div>)}</div></> : null}</section>
    <h3>Rol uyumu</h3><div className="role-fits">{roles.length ? roles.map(role => <div key={role.roleId}><div className="role-fit-label"><span>{role.roleName}</span><strong>{scoreText(role.score)}<small>/100</small></strong></div><div className="fit-track"><span style={{ width: `${role.score ?? 0}%` }} /></div><small className="muted">Veri kapsamı %{role.coverage}{role.missing.length ? ` · Eksik: ${role.missing.map(k => ATTRIBUTE_LABELS[k]).join(', ')}` : ' · Tüm gerekli özellikler mevcut'}</small></div>) : <p className="muted">Bu mevkiler için rol tanımı bulunmuyor.</p>}</div>
    <div className="attribute-groups">{actualGroups.map(group => <section key={group.name}><h3>{group.name}</h3>{group.keys.map(key => <div className="attribute" key={key}><span>{ATTRIBUTE_LABELS[key]}</span><div><span style={{ width: `${(player.attributes[key] ?? 0) * 5}%` }} /></div><strong>{player.attributes[key] ?? '—'}</strong></div>)}</section>)}</div>
    <GameEditsPanel key={`${revision}:${player.id}`} playerId={player.id} source={source} />
    <HistoryPanel id={player.id} showHidden={showHidden} />
    <p className="drawer-disclaimer">Rol puanı, bu uygulamanın açıklanabilir özellik ağırlıklarından hesaplanır. Mevki uygunluğu kontrol edilir; form ve kondisyon ayrı gösterilir. Eksik özellikler sıfır kabul edilmez.</p>
  </aside></div>;
}
