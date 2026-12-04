//! Assistant-owned presentation. No game reads, writes or authorization live here.
use super::*;

pub(super) const CANVAS: [u8; 3] = [17, 21, 34];
pub(super) const RAIL: [u8; 3] = [23, 28, 45];
pub(super) const SURFACE: [u8; 3] = [29, 36, 56];
pub(super) const RAISED: [u8; 3] = [40, 50, 74];
pub(super) const ACCENT: [u8; 3] = [164, 56, 194];
pub(super) const SELECTED: [u8; 3] = [56, 36, 66];
pub(super) const TEXT: [u8; 3] = [241, 243, 250];
pub(super) const MUTED: [u8; 3] = [182, 191, 211];
pub(super) const LINE: [u8; 3] = [56, 66, 91];
pub(super) const POSITIVE: [u8; 3] = [135, 223, 186];

pub(super) fn rail_destination(screen: Screen) -> Screen {
    match screen {
        Screen::Player | Screen::Editor | Screen::History | Screen::Development => Screen::Squad,
        Screen::Ratings => Screen::Analysis,
        Screen::Staff
        | Screen::StaffProfile
        | Screen::Scouting
        | Screen::Shortlists
        | Screen::Comparison
        | Screen::Drafts
        | Screen::Templates
        | Screen::Favourites
        | Screen::Filters
        | Screen::Help => Screen::Tools,
        screen => screen,
    }
}

impl Ui {
    pub(super) fn rgb(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        rgb: [u8; 3],
    ) -> Result<()> {
        let [red, green, blue] = rgb.map(|v| v as f32 / 255.0);
        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);
        let delta = max - min;
        let hue = if delta == 0.0 {
            0.0
        } else if max == red {
            ((green - blue) / delta).rem_euclid(6.0) / 6.0
        } else if max == green {
            ((blue - red) / delta + 2.0) / 6.0
        } else {
            ((red - green) / delta + 4.0) / 6.0
        };
        self.color(
            r,
            object,
            property,
            [hue, if max == 0.0 { 0.0 } else { delta / max }, max],
        )
    }
    /// Runtime-parsed enums, passed to fixed setters; no assumed enum ordinals.
    fn enum_setter(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        owner: &str,
        setter: &str,
        enum_type: &str,
        variant: &str,
    ) -> Result<()> {
        let class = self.class(r, UI_IMAGE, enum_type)?;
        let kind = r.type_object(class)?;
        let system = self.class(r, "mscorlib.dll", "System.Enum")?;
        let parse = self.method(
            r,
            system,
            "Parse",
            &["System.Type", "System.String"],
            "System.Object",
            true,
        )?;
        let variant = r.new_string(variant)?;
        let value = r.invoke(parse, ptr::null_mut(), &mut [kind, variant])?;
        let handle = r.retain(value)?;
        let result = (|| {
            let class = self.class(r, UI_IMAGE, owner)?;
            let method = self.method(r, class, setter, &[enum_type], "System.Void", false)?;
            let value = r.value_argument(r.object(handle)?)?;
            r.invoke(method, object, &mut [value])?;
            Ok(())
        })();
        let _ = r.release(handle);
        result
    }
}

impl State {
    pub(super) fn pad(&mut self, element: P, horizontal: f32, vertical: f32) -> Result<()> {
        for property in ["paddingLeft", "paddingRight"] {
            self.ui
                .number(&mut self.runtime, element, property, horizontal, true)?;
        }
        for property in ["paddingTop", "paddingBottom"] {
            self.ui
                .number(&mut self.runtime, element, property, vertical, true)?;
        }
        Ok(())
    }
    pub(super) fn rounded(&mut self, element: P, radius: f32) -> Result<()> {
        for property in [
            "borderTopLeftRadius",
            "borderTopRightRadius",
            "borderBottomLeftRadius",
            "borderBottomRightRadius",
        ] {
            self.ui
                .number(&mut self.runtime, element, property, radius, true)?;
        }
        Ok(())
    }
    pub(super) fn quiet(&mut self, parent: P, text: &str) -> Result<P> {
        let label = self.label(parent, text)?;
        self.ui
            .number(&mut self.runtime, label, "fontSize", 12.0, true)?;
        self.ui.rgb(&mut self.runtime, label, "color", MUTED)?;
        Ok(label)
    }
    pub(super) fn panel(&mut self, parent: P) -> Result<P> {
        let panel = self.create(ELEMENT, Some(parent))?;
        self.ui
            .rgb(&mut self.runtime, panel, "backgroundColor", SURFACE)?;
        self.pad(panel, 20.0, 20.0)?;
        self.rounded(panel, 8.0)?;
        self.ui
            .number(&mut self.runtime, panel, "marginBottom", 16.0, true)?;
        Ok(panel)
    }
    pub(super) fn primary(&mut self, button: P) -> Result<()> {
        self.ui
            .rgb(&mut self.runtime, button, "backgroundColor", ACCENT)?;
        self.ui.rgb(&mut self.runtime, button, "color", TEXT)
    }
    pub(super) fn selected_button(&mut self, button: P, selected: bool) -> Result<()> {
        self.ui.rgb(
            &mut self.runtime,
            button,
            "backgroundColor",
            if selected { SELECTED } else { RAIL },
        )?;
        self.ui.rgb(
            &mut self.runtime,
            button,
            "color",
            if selected { TEXT } else { MUTED },
        )?;
        // Do not set border colors inline; retain native USS focus feedback.
        self.ui.number(
            &mut self.runtime,
            button,
            "borderBottomWidth",
            if selected { 2.0 } else { 1.0 },
            false,
        )?;
        Ok(())
    }
    pub(super) fn vertical_scroll(&mut self, parent: P) -> Result<(P, P)> {
        let scroll = self.create("UnityEngine.UIElements.ScrollView", Some(parent))?;
        self.ui.enum_setter(
            &mut self.runtime,
            scroll,
            "UnityEngine.UIElements.ScrollView",
            "set_mode",
            "UnityEngine.UIElements.ScrollViewMode",
            "Vertical",
        )?;
        self.ui.enum_setter(
            &mut self.runtime,
            scroll,
            "UnityEngine.UIElements.ScrollView",
            "set_horizontalScrollerVisibility",
            "UnityEngine.UIElements.ScrollerVisibility",
            "Hidden",
        )?;
        self.ui.enum_setter(
            &mut self.runtime,
            scroll,
            "UnityEngine.UIElements.ScrollView",
            "set_verticalScrollerVisibility",
            "UnityEngine.UIElements.ScrollerVisibility",
            "Auto",
        )?;
        self.ui
            .number(&mut self.runtime, scroll, "minWidth", 0.0, true)?;
        self.ui
            .number(&mut self.runtime, scroll, "minHeight", 0.0, true)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.ScrollView")?;
        let get = self.ui.method(
            &mut self.runtime,
            class,
            "get_contentContainer",
            &[],
            ELEMENT,
            false,
        )?;
        let content = self.runtime.invoke(get, scroll, &mut [])?;
        self.keep_owned(content)?;
        self.ui
            .number(&mut self.runtime, content, "minWidth", 0.0, true)?;
        self.ui
            .number(&mut self.runtime, content, "flexGrow", 1.0, false)?;
        self.style_scrollbar(scroll)?;
        Ok((scroll, content))
    }
    fn style_scrollbar(&mut self, scroll: P) -> Result<()> {
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.ScrollView")?;
        let get = self.ui.method(
            &mut self.runtime,
            class,
            "get_verticalScroller",
            &[],
            "UnityEngine.UIElements.Scroller",
            false,
        )?;
        let scroller = self.runtime.invoke(get, scroll, &mut [])?;
        self.keep_owned(scroller)?;
        self.ui
            .number(&mut self.runtime, scroller, "width", 12.0, true)?;
        let mut pending = vec![(scroller, 0)];
        let mut count = 0;
        while let Some((element, depth)) = pending.pop() {
            count += 1;
            if count > 64 || depth > 6 {
                break;
            }
            let name = self.ui.name(&mut self.runtime, element)?;
            if name == "unity-low-button" || name == "unity-high-button" {
                self.ui.enumeration(
                    &mut self.runtime,
                    element,
                    "display",
                    "DisplayStyle",
                    "None",
                )?;
            } else if name == "unity-dragger" || name == "unity-tracker" {
                self.keep_owned(element)?;
                self.ui.rgb(
                    &mut self.runtime,
                    element,
                    "backgroundColor",
                    if name == "unity-dragger" { LINE } else { RAIL },
                )?;
                self.rounded(element, 4.0)?;
            }
            for child in self.ui.children(&mut self.runtime, element)? {
                pending.push((child, depth + 1));
            }
        }
        Ok(())
    }
    pub(super) fn style_input_children(&mut self, input: P) -> Result<()> {
        let mut pending = vec![(input, 0)];
        let mut count = 0;
        while let Some((element, depth)) = pending.pop() {
            count += 1;
            if count > 32 || depth > 4 {
                break;
            }
            let name = self.ui.name(&mut self.runtime, element)?;
            if name == "unity-text-input" {
                self.keep_owned(element)?;
                self.ui
                    .rgb(&mut self.runtime, element, "backgroundColor", SURFACE)?;
                self.ui.rgb(&mut self.runtime, element, "color", TEXT)?;
                self.pad(element, 12.0, 8.0)?;
                self.rounded(element, 6.0)?;
            }
            for child in self.ui.children(&mut self.runtime, element)? {
                pending.push((child, depth + 1));
            }
        }
        Ok(())
    }
    pub(super) fn build_workspace(&mut self, page: P) -> Result<()> {
        self.ui
            .rgb(&mut self.runtime, page, "backgroundColor", CANVAS)?;
        self.ui.rgb(&mut self.runtime, page, "color", TEXT)?;
        let bar = self.row(page)?;
        self.pad(bar, 24.0, 16.0)?;
        self.ui
            .number(&mut self.runtime, bar, "flexShrink", 0.0, false)?;
        self.ui
            .rgb(&mut self.runtime, bar, "backgroundColor", RAIL)?;
        let context = self.create(ELEMENT, Some(bar))?;
        self.ui
            .number(&mut self.runtime, context, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, context, "flexBasis", 180.0, true)?;
        let title = self.label(context, "Asistan")?;
        self.ui
            .named(&mut self.runtime, title, "FM27AssistantClubTitle")?;
        self.ui
            .number(&mut self.runtime, title, "fontSize", 22.0, true)?;
        self.title = Some(self.keep(title)?);
        let meta = self.quiet(context, "Kulübün ve kadron, oyunun içinde.")?;
        self.chrome_context = Some(self.keep(meta)?);
        let load = self.button(bar, "Load Game", "FM27AssistantLoadGame", self.load_action)?;
        self.ui
            .number(&mut self.runtime, load, "width", 156.0, true)?;
        self.primary(load)?;
        self.load_button = Some(self.keep(load)?);
        self.button(bar, "Oyuna dön", "FM27AssistantReturn", self.close_action)?;
        let message = self.quiet(page, "Açık kariyer doğrulanıyor…")?;
        self.pad(message, 24.0, 4.0)?;
        self.message = Some(self.keep(message)?);
        let body = self.row(page)?;
        self.ui
            .enumeration(&mut self.runtime, body, "flexWrap", "Wrap", "NoWrap")?;
        self.ui
            .number(&mut self.runtime, body, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, body, "minHeight", 0.0, true)?;
        let rail = self.create(ELEMENT, Some(body))?;
        self.ui
            .number(&mut self.runtime, rail, "width", 220.0, true)?;
        self.ui
            .number(&mut self.runtime, rail, "flexShrink", 0.0, false)?;
        self.ui
            .rgb(&mut self.runtime, rail, "backgroundColor", RAIL)?;
        self.pad(rail, 12.0, 16.0)?;
        let brand = self.label(rail, "Asistan")?;
        self.ui
            .number(&mut self.runtime, brand, "fontSize", 18.0, true)?;
        self.ui
            .number(&mut self.runtime, brand, "marginBottom", 16.0, true)?;
        let (nav, nav_content) = self.vertical_scroll(rail)?;
        self.ui
            .number(&mut self.runtime, nav, "flexGrow", 1.0, false)?;
        for (screen, label, event) in [
            (Screen::Home, "Ana sayfa", 1),
            (Screen::Squad, "Kadro", 2),
            (Screen::Tactics, "Taktik atölyesi", 180),
            (Screen::Chat, "AI Asistan", 5),
            (Screen::Analysis, "Takım analizi", 4),
            (Screen::Club, "Kulüp ve maliye", 3),
            (Screen::Tools, "Diğer araçlar", 2600),
        ] {
            let button = self.command_button(nav_content, label, event)?;
            self.ui.enumeration(
                &mut self.runtime,
                button,
                "unityTextAlign",
                "TextAnchor",
                "MiddleLeft",
            )?;
            self.ui
                .number(&mut self.runtime, button, "width", 176.0, true)?;
            self.ui
                .number(&mut self.runtime, button, "minWidth", 0.0, true)?;
            self.ui
                .number(&mut self.runtime, button, "height", 42.0, true)?;
            self.ui
                .number(&mut self.runtime, button, "marginBottom", 4.0, true)?;
            let handle = self.keep(button)?;
            self.rail_buttons.push((screen, handle));
        }
        let status = self.quiet(rail, "Asistan modu")?;
        self.ui
            .number(&mut self.runtime, status, "marginTop", 12.0, true)?;
        self.chrome_policy = Some(self.keep(status)?);
        let settings = self.command_button(rail, "Tercihler ve Editör", 6)?;
        self.ui
            .number(&mut self.runtime, settings, "width", 184.0, true)?;
        let handle = self.keep(settings)?;
        self.rail_buttons.push((Screen::Settings, handle));
        // Event 19 is deliberately available before a career is loaded.
        let help = self.command_button(rail, "Kullanım rehberi", 19)?;
        self.ui
            .number(&mut self.runtime, help, "width", 184.0, true)?;
        let (scroll, content) = self.vertical_scroll(body)?;
        self.scroll = Some(self.keep(scroll)?);
        self.ui
            .number(&mut self.runtime, scroll, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, scroll, "flexBasis", 0.0, true)?;
        self.pad(content, 28.0, 24.0)?;
        self.ui
            .number(&mut self.runtime, content, "paddingBottom", 36.0, true)?;
        self.rows = Some(self.keep_owned(content)?);
        Ok(())
    }
    pub(super) fn refresh_chrome(&mut self) -> Result<()> {
        let active = rail_destination(self.navigation_state.current);
        for (screen, handle) in self.rail_buttons.clone() {
            let button = self.runtime.object(handle)?;
            self.selected_button(button, screen == active)?;
        }
        if let Some(handle) = self.chrome_context {
            let object = self.runtime.object(handle)?;
            let text = if self.context_verified && !self.refresh_required {
                self.roster
                    .as_ref()
                    .map(|r| {
                        format!(
                            "{} oyuncu · Oyun tarihi {}",
                            r.players.len(),
                            r.summary["gameDate"].as_str().unwrap_or("bilinmiyor")
                        )
                    })
                    .unwrap_or_else(|| "Kulübünü yüklemek için Load Game.".into())
            } else if self.context_verified && self.refresh_required {
                "Aynı kariyer açık · Yenilemek için Load Game.".into()
            } else {
                "Açık kariyerin bağlantısı doğrulanıyor…".into()
            };
            self.ui.text(&mut self.runtime, object, &text)?;
            self.ui.rgb(
                &mut self.runtime,
                object,
                "color",
                if self.context_verified && !self.refresh_required && self.roster.is_some() {
                    POSITIVE
                } else {
                    MUTED
                },
            )?;
        }
        if let Some(handle) = self.chrome_policy {
            let object = self.runtime.object(handle)?;
            let text = if !self.context_verified {
                "Bağlantı doğrulanıyor…"
            } else if self.policy["editorEnabled"] == true {
                "Editör açık"
            } else {
                "Asistan modu · Editör kapalı"
            };
            self.ui.text(&mut self.runtime, object, text)?;
        }
        Ok(())
    }
    pub(super) fn screen_heading(&mut self, content: P, screen: Screen) -> Result<()> {
        let row = self.row(content)?;
        self.ui
            .number(&mut self.runtime, row, "marginBottom", 16.0, true)?;
        if screen != Screen::Home {
            let back = self.command_button(row, "Geri", 7)?;
            self.ui
                .number(&mut self.runtime, back, "width", 88.0, true)?;
        }
        let label = self.label(row, screen.label())?;
        self.ui
            .number(&mut self.runtime, label, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, label, "fontSize", 26.0, true)?;
        self.ui
            .number(&mut self.runtime, label, "marginBottom", 0.0, true)?;
        Ok(())
    }
    pub(super) fn tool_link(
        &mut self,
        parent: P,
        title: &str,
        detail: &str,
        event: usize,
    ) -> Result<()> {
        let row = self.row(parent)?;
        self.ui
            .number(&mut self.runtime, row, "marginBottom", 12.0, true)?;
        let button = self.command_button(row, title, event)?;
        self.ui
            .number(&mut self.runtime, button, "width", 208.0, true)?;
        let label = self.quiet(row, detail)?;
        self.ui
            .number(&mut self.runtime, label, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, label, "flexBasis", 240.0, true)?;
        self.ui
            .number(&mut self.runtime, label, "paddingTop", 9.0, true)?;
        Ok(())
    }
    pub(super) fn draw_tools(&mut self, content: P) -> Result<()> {
        self.paragraph(
            content,
            "Oyuncu takibi, kulüp araçları ve düzenleme işlerini burada bulabilirsin.",
        )?;
        for (title, links) in [
            (
                "Oyuncu takibi",
                vec![
                    (
                        "Oyuncu ara",
                        "Kadronu mevki, rol ve özelliklere göre filtrele.",
                        60,
                    ),
                    ("Listelerim", "Takip ettiğin oyuncuları bir arada tut.", 73),
                    ("Favoriler", "İşaretlediğin oyunculara dön.", 59),
                    ("Karşılaştırma", "Seçtiğin oyuncuları yan yana incele.", 75),
                    (
                        "Kayıtlı filtreler",
                        "Daha önce kaydettiğin aramaları aç.",
                        800,
                    ),
                ],
            ),
            (
                "Kulüp ve analiz",
                vec![
                    ("Personel", "Teknik ekibini incele.", 2300),
                    (
                        "Analiz ağırlıkları",
                        "Rol analizinde kullanılan tercihleri düzenle.",
                        900,
                    ),
                ],
            ),
            (
                "Düzenleme araçları",
                vec![
                    (
                        "Taslaklar ve kayıt",
                        "Hazırlanan değişiklikleri incele ve yönet.",
                        28,
                    ),
                    (
                        "Şablon ve kopyalama",
                        "Düzenleme şablonları ile CSV araçlarını aç.",
                        500,
                    ),
                ],
            ),
        ] {
            self.heading(content, title)?;
            for (title, detail, event) in links {
                self.tool_link(content, title, detail, event)?;
            }
        }
        self.tool_link(
            content,
            "Kullanım rehberi",
            "Load Game, gözlem, AI ve Editör hakkında yardım.",
            19,
        )
    }
    pub(super) fn draw_home(&mut self, content: P, roster: &Roster) -> Result<()> {
        let intro = self.label(content, "Takımın için bir sonraki adım.")?;
        self.ui
            .number(&mut self.runtime, intro, "fontSize", 20.0, true)?;
        self.ui
            .number(&mut self.runtime, intro, "marginBottom", 8.0, true)?;
        self.quiet(
            content,
            "Kadronu incele, oyun planını geliştir veya Asistan’a danış.",
        )?;
        let row = self.row(content)?;
        self.ui
            .number(&mut self.runtime, row, "marginTop", 24.0, true)?;
        let workshop = self.panel(row)?;
        self.ui
            .number(&mut self.runtime, workshop, "flexGrow", 2.0, false)?;
        self.ui
            .number(&mut self.runtime, workshop, "flexBasis", 360.0, true)?;
        self.ui
            .number(&mut self.runtime, workshop, "marginRight", 16.0, true)?;
        self.heading(workshop, "Oyun planını birlikte kuralım")?;
        self.paragraph(workshop, "İstediğin futbolu anlat. AI, kadrona göre iki evreli dizilişi ve oyuncu rollerini hazırlasın.")?;
        let prepare = self.command_button(workshop, "AI ile taktik hazırla", 1620)?;
        self.primary(prepare)?;
        self.quiet(workshop, "Hazırla → İncele → .fmf kaydet")?;
        let aside = self.panel(row)?;
        self.ui
            .number(&mut self.runtime, aside, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, aside, "flexBasis", 220.0, true)?;
        self.heading(aside, "AI Asistan")?;
        self.paragraph(
            aside,
            "Takımın, oyuncuların ve tercihlerinin üzerine konuş.",
        )?;
        self.command_button(aside, "Sohbeti aç", 5)?;
        self.heading(content, "Kadrona genel bakış")?;
        self.quiet(
            content,
            &format!(
                "{} oyuncu · İlk 5 oyuncu gösteriliyor",
                roster.players.len()
            ),
        )?;
        let header = self.row(content)?;
        self.ui
            .enumeration(&mut self.runtime, header, "flexWrap", "Wrap", "NoWrap")?;
        self.pad(header, 12.0, 10.0)?;
        for (index, text) in ["OYUNCU", "MEVKİ", "KONDİSYON"].iter().enumerate() {
            let label = self.quiet(header, text)?;
            if index == 0 {
                self.ui
                    .number(&mut self.runtime, label, "flexGrow", 1.0, false)?;
                self.ui
                    .number(&mut self.runtime, label, "flexBasis", 160.0, true)?;
            } else {
                self.ui.number(
                    &mut self.runtime,
                    label,
                    "width",
                    if index == 1 { 180.0 } else { 100.0 },
                    true,
                )?;
            }
        }
        for (i, player) in roster.players.iter().take(5).enumerate() {
            let row = self.row(content)?;
            self.ui
                .enumeration(&mut self.runtime, row, "flexWrap", "Wrap", "NoWrap")?;
            self.pad(row, 12.0, 4.0)?;
            if i % 2 == 0 {
                self.ui
                    .rgb(&mut self.runtime, row, "backgroundColor", RAIL)?;
            }
            let values = player_columns(player);
            // Existing squad row events preserve the same player identity rules.
            let name_cell = self.create(ELEMENT, Some(row))?;
            self.ui
                .number(&mut self.runtime, name_cell, "flexGrow", 1.0, false)?;
            self.ui
                .number(&mut self.runtime, name_cell, "flexBasis", 160.0, true)?;
            self.ui
                .number(&mut self.runtime, name_cell, "minWidth", 0.0, true)?;
            let name = self.command_button(name_cell, &values[0], 100 + i)?;
            self.ui.enumeration(
                &mut self.runtime,
                name,
                "unityTextAlign",
                "TextAnchor",
                "MiddleLeft",
            )?;
            self.ui.rgb(
                &mut self.runtime,
                name,
                "backgroundColor",
                if i % 2 == 0 { RAIL } else { CANVAS },
            )?;
            self.ui
                .number(&mut self.runtime, name, "marginBottom", 0.0, true)?;
            self.pad(name, 0.0, 8.0)?;
            for property in [
                "borderTopWidth",
                "borderBottomWidth",
                "borderLeftWidth",
                "borderRightWidth",
            ] {
                self.ui
                    .number(&mut self.runtime, name, property, 0.0, false)?;
            }
            let position = self.quiet(row, &values[1])?;
            self.ui
                .number(&mut self.runtime, position, "width", 180.0, true)?;
            self.ui
                .number(&mut self.runtime, position, "paddingTop", 12.0, true)?;
            let condition = self.label(row, &values[5])?;
            self.ui
                .number(&mut self.runtime, condition, "width", 100.0, true)?;
            self.ui
                .number(&mut self.runtime, condition, "paddingTop", 12.0, true)?;
        }
        let actions = self.row(content)?;
        self.ui
            .number(&mut self.runtime, actions, "marginTop", 16.0, true)?;
        self.command_button(actions, "Tüm kadroyu aç", 2)?;
        self.command_button(actions, "Takım analizini aç", 4)?;
        if self.policy["editorEnabled"] == true {
            self.quiet(
                content,
                "Editör açık. Değişiklikleri oyuncu profillerinden hazırlayabilirsin.",
            )?;
        }
        Ok(())
    }
}
