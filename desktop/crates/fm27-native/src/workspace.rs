//! Assistant-owned navigation. It does not register fabricated game panel IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Screen {
    #[default]
    Home,
    Squad,
    Staff,
    StaffProfile,
    Player,
    Club,
    Analysis,
    Chat,
    Settings,
    Editor,
    History,
    Drafts,
    Scouting,
    Shortlists,
    Comparison,
    Development,
    Tactics,
    Templates,
    Favourites,
    Filters,
    Help,
    Ratings,
    Tools,
}
impl Screen {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Home => "Ana sayfa",
            Self::Squad => "Kadro",
            Self::Staff => "Personel",
            Self::StaffProfile => "Personel profili",
            Self::Player => "Oyuncu profili",
            Self::Club => "Kulüp ve maliye",
            Self::Analysis => "Takım analizi",
            Self::Chat => "Yapay zekâ asistanı",
            Self::Settings => "Asistan tercihleri",
            Self::Editor => "Oyunda düzenle",
            Self::History => "Değişiklik geçmişi",
            Self::Drafts => "Taslaklar ve toplu kayıt",
            Self::Scouting => "Oyuncu ara ve filtrele",
            Self::Shortlists => "Oyuncu listelerim",
            Self::Comparison => "Oyuncu karşılaştırma",
            Self::Development => "Gözlem ve gelişim geçmişi",
            Self::Tactics => "Taktik atölyesi",
            Self::Templates => "Şablonlar, kopyalama ve CSV",
            Self::Favourites => "Favori oyuncular",
            Self::Filters => "Kayıtlı arama filtreleri",
            Self::Help => "Asistan kullanım rehberi",
            Self::Ratings => "Analiz ağırlıkları",
            Self::Tools => "Diğer araçlar",
        }
    }
}
#[derive(Default)]
pub(crate) struct Navigation {
    pub current: Screen,
    history: Vec<Screen>,
}
impl Navigation {
    pub fn go(&mut self, screen: Screen) {
        if screen != self.current {
            if self.history.len() == 16 {
                self.history.remove(0);
            }
            self.history.push(self.current);
            self.current = screen;
        }
    }
    pub fn back(&mut self) {
        self.current = self.history.pop().unwrap_or_default();
    }
    pub fn home(&mut self) {
        self.current = Screen::Home;
        self.history.clear();
    }
    pub fn retain_player_context(&mut self, player_exists: bool) {
        if player_exists {
            return;
        }
        let needs_player = |screen: &Screen| {
            matches!(
                screen,
                Screen::Player | Screen::Editor | Screen::History | Screen::Development
            )
        };
        self.history.retain(|screen| !needs_player(screen));
        if needs_player(&self.current) {
            self.current = Screen::Squad;
        }
    }
}
/// Turkish product labels; never expose transport field identifiers as UI labels.
pub(crate) fn field_label(key: &str) -> &str {
    match key {
        "acceleration" => "Hızlanma",
        "pace" => "Hız",
        "stamina" => "Dayanıklılık",
        "strength" => "Güç",
        "agility" => "Çeviklik",
        "jumpingReach" => "Zıplama",
        "passing" => "Pas",
        "firstTouch" => "İlk kontrol",
        "technique" => "Teknik",
        "dribbling" => "Top sürme",
        "finishing" => "Bitiricilik",
        "crossing" => "Orta",
        "tackling" => "Top kapma",
        "marking" => "Markaj",
        "heading" => "Kafa",
        "positioning" => "Pozisyon alma",
        "anticipation" => "Önsezi",
        "decisions" => "Karar",
        "vision" => "Vizyon",
        "offTheBall" => "Topsuz alan",
        "teamwork" => "Takım oyunu",
        "workRate" => "Çalışkanlık",
        "composure" => "Soğukkanlılık",
        "concentration" => "Konsantrasyon",
        "reflexes" => "Refleks",
        "handling" => "Elle kontrol",
        "aerialReach" => "Hava hakimiyeti",
        "oneOnOnes" => "Bire bir",
        "kicking" => "Ayakla dağıtım",
        "balance" => "Denge",
        "naturalFitness" => "Doğal kondisyon",
        "leftFoot" => "Sol ayak kullanımı",
        "rightFoot" => "Sağ ayak kullanımı",
        "corners" => "Korner",
        "freeKickTaking" => "Serbest vuruş",
        "longShots" => "Uzaktan şut",
        "longThrows" => "Uzun taç",
        "penaltyTaking" => "Penaltı",
        "aggression" => "Agresiflik",
        "bravery" => "Cesaret",
        "determination" => "Kararlılık",
        "flair" => "Özel yetenek",
        "leadership" => "Liderlik",
        "commandOfArea" => "Alan hakimiyeti",
        "communication" => "İletişim",
        "eccentricity" => "Eksantriklik",
        "rushingOut" => "Kale dışına çıkma",
        "tendencyToPunch" => "Yumruklama eğilimi",
        "throwing" => "Elle dağıtım",
        "consistency" => "İstikrar",
        "importantMatches" => "Önemli maçlar",
        "injuryProneness" => "Sakatlık yatkınlığı",
        "versatility" => "Çok yönlülük",
        "professionalism" => "Profesyonellik",
        "ambition" => "Hırs",
        "pressure" => "Baskıyla başa çıkma",
        "temperament" => "Mizaç",
        "loyalty" => "Sadakat",
        "adaptability" => "Uyum sağlama",
        "sportsmanship" => "Sportmenlik",
        "controversy" => "Tartışma eğilimi",
        "dirtiness" => "Sertlik",
        "positionGoalkeeper" => "Kaleci yatkınlığı",
        "positionDefenderLeft" => "Sol savunmacı yatkınlığı",
        "positionDefenderCentre" => "Merkez savunmacı yatkınlığı",
        "positionDefenderRight" => "Sağ savunmacı yatkınlığı",
        "positionDefensiveMidfielder" => "Ön libero yatkınlığı",
        "positionWingBackLeft" => "Sol kanat bek yatkınlığı",
        "positionWingBackRight" => "Sağ kanat bek yatkınlığı",
        "positionMidfielderLeft" => "Sol orta saha yatkınlığı",
        "positionMidfielderCentre" => "Merkez orta saha yatkınlığı",
        "positionMidfielderRight" => "Sağ orta saha yatkınlığı",
        "positionAttackingMidfielderLeft" => "Sol hücum orta saha yatkınlığı",
        "positionAttackingMidfielderCentre" => "Merkez hücum orta saha yatkınlığı",
        "positionAttackingMidfielderRight" => "Sağ hücum orta saha yatkınlığı",
        "positionStriker" => "Santrfor yatkınlığı",
        "currentReputation" => "Mevcut itibar (ham puan)",
        "homeReputation" => "Yerel itibar (ham puan)",
        "worldReputation" => "Dünya itibarı (ham puan)",
        "currentAbility" => "Mevcut yetenek (CA)",
        "potentialAbility" => "Potansiyel yetenek (PA)",
        "conditionPercent" => "Kondisyon",
        "matchSharpnessPercent" => "Maç hazırlığı",
        "morale" => "Moral (ham seviye)",
        "fatigue" => "Yorgunluk (ham değer)",
        "heightCm" => "Boy",
        "playerWeeklyWage" => "Oyuncunun haftalık maaşı",
        "contractEndDate" => "Sözleşme bitiş tarihi",
        "keepHistoryAfterRetirement" => "Emeklilikten sonra geçmişi sakla",
        "clubBalance" => "Kulüp bakiyesi",
        "clubTransferBudget" => "Transfer bütçesi",
        "clubWeeklyWageBudget" => "Haftalık maaş bütçesi",
        "clubTrainingFacilities" => "Antrenman seviyesi",
        "clubYouthFacilities" => "Altyapı tesisleri",
        "clubYouthCoaching" => "Altyapı antrenörlüğü",
        "clubYouthRecruitment" => "Genç oyuncu alımı",
        "clubYouthImportance" => "Altyapıya verilen önem",
        "clubCorporateFacilities" => "Kurumsal tesisler",
        "clubReputation" => "Kulüp itibarı (ham puan)",
        "wageDisplay" => "Ücret",
        "endDateDisplay" => "Sözleşme bitişi",
        "timeRemainingDisplay" => "Kalan süre",
        _ => "Diğer özellik",
    }
}
pub(crate) fn unit_label(key: &str) -> &str {
    match key {
        "boolean" => "Açık / kapalı",
        "conditionPercent" => "%",
        "sharpnessPercent" => "% (yeni değer 1–100)",
        "moraleLevel" => "1–20 (0 düzenlenemez)",
        "fatigue" => "−500–1000 (0 geçerli)",
        "centimetres" => "cm (yeni değer 150–212)",
        "facilityLevel" => "1–20 (varsayılan değer yazılmaz)",
        "ability" => "1–200",
        "attribute" => "1–20",
        "reputation" => "0–10000 (yeni değer 1–10000)",
        "positionProficiency" => "0–20 (yeni değer 1–20)",
        "moneyGbp" => "GBP",
        "weeklyWageGbp" => "GBP / hafta",
        "calendarDate" => "Tarih · YYYY-MM-DD",
        _ => "Bilinmiyor",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn back_restores_the_actual_path_and_home_discards_old_player_routes() {
        let mut n = Navigation::default();
        n.go(Screen::Squad);
        n.go(Screen::Player);
        n.back();
        assert_eq!(n.current, Screen::Squad);
        n.go(Screen::Club);
        n.home();
        n.back();
        assert_eq!(n.current, Screen::Home);
        for _ in 0..100 {
            n.go(Screen::Squad);
            n.go(Screen::Player);
        }
        assert_eq!(n.history.len(), 16);
    }
}
