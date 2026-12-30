// Glue Meteor Horizon ke `Game` (module `crate::game::meteor_horizon_glue`).
// Helper injection memanggil method `meteor_*` di sini. State + setting +
// logika murni ada di runtime.rs (`meteor_horizon_rt`).

use crate::game::meteor_horizon_rt as rt;
use crate::game::{Game, Screen};
use horizon_client::items::ItemStack;
use horizon_client::menu::Input;
use horizon_client::text::Text;

impl Game<'_> {
    // ------------------------------------------------------------ settings

    pub(super) fn meteor_value(&self, key: &str) -> String {
        match self.native_setting(rt::ID, key) {
            Some(v) if !v.is_empty() => v,
            _ => rt::setting(key).map_or("", |s| s.default).to_string(),
        }
    }

    pub(super) fn meteor_on(&self, key: &str) -> bool {
        self.meteor_value(key) == "true"
    }

    /// Angka setting dalam satuan asli (disimpan x100).
    pub(super) fn meteor_num(&self, key: &str) -> f64 {
        self.meteor_value(key).parse::<i64>().unwrap_or(0) as f64 / 100.0
    }

    pub(super) fn meteor_set(&mut self, key: &str, value: &str) {
        self.native_set_setting(rt::ID, key, value);
    }

    pub(super) fn meteor_notify(&mut self, text: String) {
        self.native_client_action_bar(Text::literal(text), false);
    }

    pub(super) fn meteor_settings(&self) -> Vec<String> {
        rt::SETTINGS
            .iter()
            .map(|s| rt::button_label(s, &self.meteor_value(s.key)))
            .collect()
    }

    pub(super) fn meteor_settings_click(&mut self, button: usize) {
        let Some(s) = rt::SETTINGS.get(button) else {
            return;
        };
        let next = rt::next_value(s, &self.meteor_value(s.key));
        self.meteor_set(s.key, &next);
    }

    // ------------------------------------------------------------ keybinds

    pub(super) fn meteor_key(&mut self, key: &str, pressed: bool) {
        if !pressed || !self.native_playing() {
            return;
        }
        for (name, setting, label) in [
            ("toggle_hitboxes", "hitboxes_enabled", "Hitboxes"),
            ("toggle_attribute_swap", "swap_enabled", "Attribute Swap"),
            ("toggle_better_tooltips", "tooltips_enabled", "Better Tooltips"),
        ] {
            if key == self.native_mod_key(rt::ID, name, "key.keyboard.unknown")
                && key != "key.keyboard.unknown"
            {
                let now = !self.meteor_on(setting);
                self.meteor_set(setting, if now { "true" } else { "false" });
                self.meteor_notify(format!("{label}: {}", if now { "ON" } else { "OFF" }));
                return;
            }
        }
        if key == self.native_mod_key(rt::ID, "toggle_freecam", "key.keyboard.unknown")
            && key != "key.keyboard.unknown"
        {
            self.meteor_toggle_freecam();
        }
    }

    // ------------------------------------------------------------ freecam

    pub(super) fn meteor_toggle_freecam(&mut self) {
        let active = rt::with_state(|s| s.freecam.is_some());
        if active {
            rt::with_state(|s| s.freecam = None);
            self.meteor_notify("Freecam: OFF".into());
            return;
        }
        let Some(camera) = self.native_camera() else {
            return;
        };
        let fc = rt::Freecam {
            pos: camera.position,
            yaw: self.yaw,
            pitch: self.pitch,
            player_yaw: self.yaw,
            player_pitch: self.pitch,
        };
        rt::with_state(|s| s.freecam = Some(fc));
        self.meteor_notify("Freecam: ON".into());
    }

    pub(super) fn meteor_camera_pose(
        &self,
        position: &mut [f64; 3],
        yaw: &mut f32,
        pitch: &mut f32,
    ) {
        rt::with_state(|s| {
            if let Some(fc) = &s.freecam {
                *position = fc.pos;
                *yaw = fc.yaw;
                *pitch = fc.pitch;
            }
        });
    }

    pub(super) fn meteor_movement_input(
        &self,
        forward: &mut f32,
        strafe: &mut f32,
        jump: &mut bool,
        sneak: &mut bool,
    ) {
        if rt::with_state(|s| s.freecam.is_some()) {
            *forward = 0.0;
            *strafe = 0.0;
            *jump = false;
            *sneak = false;
        }
    }

    pub(super) fn meteor_hurt(&mut self) {
        if rt::with_state(|s| s.freecam.is_some())
            && self.meteor_on("freecam_toggle_on_damage")
        {
            rt::with_state(|s| s.freecam = None);
            self.meteor_notify("Freecam: OFF (kena damage)".into());
        }
    }

    fn meteor_tick_freecam(&mut self) {
        if !rt::with_state(|s| s.freecam.is_some()) || !self.native_playing() {
            return;
        }
        // Mouse memutar kamera freecam: selisih yaw/pitch player sejak tick
        // lalu dipindah ke freecam, player dikembalikan ke arah semula.
        let (dyaw, dpitch) = rt::with_state(|s| match &mut s.freecam {
            Some(fc) => {
                let d = (self.yaw - fc.player_yaw, self.pitch - fc.player_pitch);
                fc.yaw += d.0;
                fc.pitch = (fc.pitch + d.1).clamp(-90.0, 90.0);
                d
            }
            None => (0.0, 0.0),
        });
        let _ = (dyaw, dpitch);
        rt::with_state(|s| {
            if let Some(fc) = &s.freecam {
                self.yaw = fc.player_yaw;
                self.pitch = fc.player_pitch;
            }
        });

        let down = |game: &mut Game<'_>, name: &str| {
            game.native_mapping(name).is_some_and(|(d, _)| d)
        };
        let mut speed = self.meteor_num("freecam_speed");
        if down(self, "key.sprint") {
            speed *= 3.0;
        }
        let step = speed * 0.5;
        let (f, b, r, l, j, sn) = (
            down(self, "key.forward"),
            down(self, "key.back"),
            down(self, "key.right"),
            down(self, "key.left"),
            down(self, "key.jump"),
            down(self, "key.sneak"),
        );
        rt::with_state(|s| {
            let Some(fc) = &mut s.freecam else {
                return;
            };
            let forward = rt::look_dir(fc.yaw, fc.pitch);
            let yaw_rad = (fc.yaw as f64).to_radians();
            let right = [yaw_rad.cos(), 0.0, yaw_rad.sin()];
            let mut delta = [0.0f64; 3];
            if f {
                delta = rt::add(delta, rt::scale(forward, step));
            }
            if b {
                delta = rt::add(delta, rt::scale(forward, -step));
            }
            if r {
                delta = rt::add(delta, rt::scale(right, step));
            }
            if l {
                delta = rt::add(delta, rt::scale(right, -step));
            }
            if j {
                delta[1] += step;
            }
            if sn {
                delta[1] -= step;
            }
            fc.pos = rt::add(fc.pos, delta);
        });
    }

    // ------------------------------------------------------------ tick

    pub(super) fn meteor_tick(&mut self) {
        if !self.native_window() {
            return;
        }
        // Swap-back Attribute Swap. Delay 1 = tick berikutnya.
        let swap_back = rt::with_state(|s| match &mut s.swap_back {
            Some((slot, left)) => {
                if *left <= 1 {
                    let slot = *slot;
                    s.swap_back = None;
                    Some(slot)
                } else {
                    *left -= 1;
                    None
                }
            }
            None => None,
        });
        if let Some(slot) = swap_back {
            self.meteor_select_slot(slot);
        }

        // Jarak jatuh buat skor Density di Smart swap.
        if !rt::with_state(|s| s.freecam.is_some())
            && let Some(camera) = self.native_camera()
        {
            let y = camera.position[1];
            rt::with_state(|s| {
                if let Some(prev) = s.prev_y {
                    let dy = prev - y;
                    if dy > 0.02 {
                        s.fall_dist += dy;
                    } else {
                        s.fall_dist = 0.0;
                    }
                }
                s.prev_y = Some(y);
            });
        }

        self.meteor_tick_freecam();

        // Quick-move dari shift+drag.
        let queued = rt::with_state(|s| std::mem::take(&mut s.queued_quick_move));
        for slot in queued {
            self.menu_click(Some(slot), 0, Input::QuickMove);
        }

        // Aksi inventory (sort/steal/dump) setelah delay.
        let action = rt::with_state(|s| match &mut s.pending_inv {
            Some((action, left)) => {
                if *left == 0 {
                    let action = *action;
                    s.pending_inv = None;
                    Some(action)
                } else {
                    *left -= 1;
                    None
                }
            }
            None => None,
        });
        if let Some(action) = action {
            match action {
                rt::InvAction::Sort => self.meteor_sort(),
                rt::InvAction::Steal => self.meteor_steal_dump(true),
                rt::InvAction::Dump => self.meteor_steal_dump(false),
            }
        }
    }

    // ------------------------------------------------------------ combat

    /// Ganti hotbar slot + kabari server (packet SetCarriedItem), urutan
    /// packet terjaga sebelum Attack/STAB yang menyusul. Mengembalikan
    /// true kalau packet terkirim (artinya main di server/remote; di
    /// singleplayer lokal packet gagal dan game membaca item baru sendiri).
    pub(super) fn meteor_select_slot(&mut self, slot: usize) -> bool {
        if slot > 8 || slot == self.selected {
            return false;
        }
        self.selected = slot;
        use horizon_protocol::packets::play::{Serverbound, SetCarriedItem};
        self.native_send_packet(Serverbound::SetCarriedItem(SetCarriedItem {
            slot: slot as i16,
        }))
        .is_ok()
    }

    fn meteor_stack(&self, slot: usize) -> Option<&ItemStack> {
        self.inventory.get(slot).and_then(|s| s.as_ref())
    }

    /// Skor Smart buat satu stack pas mukul entity. None = tidak dipilih.
    /// Spear sengaja tidak ikut skor melee (dia buat Lunge/Hitbox).
    fn meteor_smart_score(&self, stack: &ItemStack) -> Option<f64> {
        let id = &stack.item;
        let lvl = |ench: &str| stack.enchantment_level(ench) as f64;
        let fall = rt::with_state(|s| s.fall_dist).min(20.0);
        if rt::is_sword(id) {
            if !self.meteor_on("swap_sword") {
                return None;
            }
            let mut score = rt::weapon_base_damage(id);
            if self.meteor_on("swap_sharpness") && lvl("minecraft:sharpness") > 0.0 {
                score += 0.5 + 0.5 * lvl("minecraft:sharpness");
            }
            // Tipe target (undead/arthropod) tidak terbaca di API lama,
            // jadi Smite/Bane dihitung setengah.
            if self.meteor_on("swap_smite") {
                score += 1.25 * lvl("minecraft:smite");
            }
            if self.meteor_on("swap_bane") {
                score += 1.25 * lvl("minecraft:bane_of_arthropods");
            }
            if self.meteor_on("swap_fire_aspect") {
                score += 2.0 * lvl("minecraft:fire_aspect");
            }
            if self.meteor_on("swap_looting") {
                score += 0.5 * lvl("minecraft:looting");
            }
            if self.meteor_on("swap_sweeping") {
                score += 0.5 * lvl("minecraft:sweeping_edge");
            }
            Some(score)
        } else if rt::is_mace(id) {
            if !self.meteor_on("swap_mace") {
                return None;
            }
            let density = lvl("minecraft:density");
            let breach = lvl("minecraft:breach");
            let wind = lvl("minecraft:wind_burst");
            let any_enabled = (density > 0.0 && self.meteor_on("swap_density"))
                || (breach > 0.0 && self.meteor_on("swap_breach"))
                || (wind > 0.0 && self.meteor_on("swap_wind_burst"));
            if !any_enabled && !self.meteor_on("swap_regular_mace") {
                return None;
            }
            let mut score = rt::weapon_base_damage(id);
            if self.meteor_on("swap_density") {
                // Density: +0.5 damage per blok jatuh per level.
                score += fall * 0.5 * density;
            }
            if self.meteor_on("swap_breach") {
                // Armor target tidak terbaca di API lama; bonus tetap
                // moderat biar sword tetap menang di tanah.
                score += 1.0 * breach;
            }
            if self.meteor_on("swap_wind_burst") && fall > 1.0 {
                score += 0.5 * wind;
            }
            Some(score)
        } else if rt::is_weapon(id) && !rt::is_spear(id) {
            if !self.meteor_on("swap_other") {
                return None;
            }
            let mut score = rt::weapon_base_damage(id);
            if self.meteor_on("swap_impaling") {
                score += 2.5 * lvl("minecraft:impaling");
            }
            if self.meteor_on("swap_sharpness") && lvl("minecraft:sharpness") > 0.0 {
                score += 0.5 + 0.5 * lvl("minecraft:sharpness");
            }
            Some(score)
        } else {
            None
        }
    }

    /// Slot spear terbaik: Lunge tertinggi kalau `lunge`, selain itu
    /// spear apa saja (utamakan yang tanpa Lunge buat mode Hitbox).
    fn meteor_spear_slot(&self, lunge: bool) -> Option<usize> {
        let mut best: Option<(u32, usize)> = None;
        for i in 0..9 {
            let Some(stack) = self.meteor_stack(i) else {
                continue;
            };
            if !rt::is_spear(&stack.item) {
                continue;
            }
            let level = stack.enchantment_level("minecraft:lunge");
            if lunge && level == 0 {
                continue;
            }
            let rank = if lunge { level } else { u32::MAX - level };
            if best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, i));
            }
        }
        best.map(|(_, i)| i)
    }

    /// Slot tujuan swap, atau None kalau klik ini tidak usah swap.
    fn meteor_swap_target(&self, entity_hit: bool) -> Option<usize> {
        if !self.meteor_on("swap_enabled") {
            return None;
        }
        if self.meteor_on("swap_only_on_weapon")
            && !self.held().is_some_and(|s| rt::is_weapon(&s.item))
        {
            return None;
        }
        let current = self.selected;
        let smart = self.meteor_value("swap_mode") == "1";
        let target = if !smart {
            // Simple: slot tetap. Klik udara cuma swap kalau
            // swap-on-miss ON (ini yang bikin spear Lunge jalan).
            if !entity_hit && !self.meteor_on("swap_on_miss") {
                return None;
            }
            (self.meteor_num("swap_target_slot") as i64 - 1).clamp(0, 8) as usize
        } else if entity_hit {
            if self.meteor_on("swap_durability_saver") {
                // Slot kosong / item yang tidak bisa rusak.
                (0..9).find(|&i| match self.meteor_stack(i) {
                    Some(stack) => self
                        .items()
                        .get(&stack.item)
                        .is_none_or(|info| info.max_damage == 0),
                    None => true,
                })?
            } else {
                let mut best: Option<(f64, usize)> = None;
                for i in 0..9 {
                    let Some(stack) = self.meteor_stack(i) else {
                        continue;
                    };
                    if let Some(score) = self.meteor_smart_score(stack)
                        && best.is_none_or(|(s, _)| score > s)
                    {
                        best = Some((score, i));
                    }
                }
                best.map(|(_, i)| i)?
            }
        } else {
            // Smart klik udara/miss: spear Lunge (kayak Meteor), atau
            // spear buat reach kalau ada entity di jangkauan spear.
            if !self.meteor_on("swap_spear") {
                return None;
            }
            if self.meteor_on("swap_spear_hitbox")
                && self.meteor_ray_target(0.0, 1.5, false).is_some()
                && let Some(slot) = self.meteor_spear_slot(false)
            {
                slot
            } else if self.meteor_on("swap_lunge") {
                self.meteor_spear_slot(true)?
            } else {
                return None;
            }
        };
        (target != current).then_some(target)
    }

    /// Eksekusi swap ke `slot`.
    ///
    /// Bug lama: di server, game memutuskan "ini spear, kirim STAB"
    /// dari item SEBELUM hook ini jalan. Jadi swap ke spear cuma
    /// mengganti hotbar, attack biasa yang terkirim, Lunge tidak
    /// pernah trigger. Perbaikannya: kalau packet terkirim (remote),
    /// kita kirim sendiri packet yang benar sesudah SetCarriedItem
    /// (STAB buat spear, Attack buat lepas dari spear) lalu cancel
    /// attack bawaan game. Di singleplayer lokal packet gagal,
    /// tidak di-cancel, dan game membaca item baru sendiri.
    fn meteor_do_swap(&mut self, slot: usize, expanded_id: Option<u32>, canceled: &mut bool) {
        let current = self.selected;
        let from_spear = self.held().is_some_and(|s| rt::is_spear(&s.item));
        let to_spear = self
            .meteor_stack(slot)
            .is_some_and(|s| rt::is_spear(&s.item));
        let remote = self.meteor_select_slot(slot);
        let swap_back = self.meteor_on("swap_back");
        let delay = self.meteor_num("swap_back_delay") as u32;
        if remote {
            use horizon_protocol::packets::play::{Attack, PlayerAction, Serverbound};
            if to_spear && !from_spear {
                // STAB: action 9, sama kayak jab spear bawaan game.
                let _ = self.native_send_packet(Serverbound::PlayerAction(PlayerAction {
                    action: 9,
                    pos: [0; 3],
                    direction: 0,
                    sequence: 0,
                }));
                *canceled = true;
            } else if from_spear && !to_spear {
                if let Some(id) = expanded_id.or_else(|| self.meteor_ray_target(0.0, 0.0, false)) {
                    let _ = self
                        .native_send_packet(Serverbound::Attack(Attack { id: id as i32 }));
                }
                // Cancel biar game tidak kirim STAB pakai item baru.
                *canceled = true;
            } else if let Some(id) = expanded_id {
                let _ =
                    self.native_send_packet(Serverbound::Attack(Attack { id: id as i32 }));
                *canceled = true;
            }
            if swap_back && delay == 0 {
                self.meteor_select_slot(current);
                return;
            }
        }
        if swap_back {
            rt::with_state(|s| s.swap_back = Some((current, delay.max(1))));
        }
    }

    /// Entity yang box-nya (diperbesar `expand`) kena ray crosshair
    /// dalam reach + `reach_bonus`. Mengembalikan id entity.
    fn meteor_ray_target(&self, expand: f64, reach_bonus: f64, players_only: bool) -> Option<u32> {
        let (eye, dir) = self.aim()?;
        let reach = self.entity_reach + reach_bonus;
        // Blok di depan entity menghalangi.
        let block_dist = self.pick_unfiltered().map(|hit| {
            let d = [
                hit.point[0] - eye[0],
                hit.point[1] - eye[1],
                hit.point[2] - eye[2],
            ];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        });
        let mut best: Option<(f64, u32)> = None;
        for e in self.native_client_entities() {
            if !e.alive || e.spectator {
                continue;
            }
            if players_only && e.player_uuid.is_none() {
                continue;
            }
            let lo = [
                e.bounds[0][0] - expand,
                e.bounds[0][1] - expand,
                e.bounds[0][2] - expand,
            ];
            let hi = [
                e.bounds[1][0] + expand,
                e.bounds[1][1] + expand,
                e.bounds[1][2] + expand,
            ];
            if let Some(dist) = rt::ray_hit(eye, dir, lo, hi) {
                if dist <= reach
                    && block_dist.is_none_or(|bd| dist < bd)
                    && best.is_none_or(|(d, _)| dist < d)
                {
                    best = Some((dist, e.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// Target Hitboxes: box diperbesar, kalau vanilla meleset.
    fn meteor_expanded_target(&self) -> Option<u32> {
        if !self.meteor_on("hitboxes_enabled") {
            return None;
        }
        if self.meteor_on("hitboxes_only_on_weapon")
            && !self.held().is_some_and(|s| rt::is_weapon(&s.item))
        {
            return None;
        }
        let expand = self.meteor_num("hitboxes_expand");
        if expand <= 0.0 {
            return None;
        }
        let players_only = self.meteor_value("hitboxes_targets") == "0";
        self.meteor_ray_target(expand, 0.0, players_only)
    }

    /// Attack key: Attribute Swap sebelum hit; Hitboxes kalau vanilla
    /// meleset tapi box yang diperbesar kena -> kirim Attack sendiri.
    pub(super) fn meteor_interaction(&mut self, button: i32, canceled: &mut bool) {
        if button != 0 || !self.native_playing() {
            return;
        }
        let entity_hit = self.mob_hit().is_some();
        let expanded = if entity_hit {
            None
        } else {
            self.meteor_expanded_target()
        };
        if let Some(slot) = self.meteor_swap_target(entity_hit || expanded.is_some()) {
            self.meteor_do_swap(slot, expanded, canceled);
            return;
        }
        if let Some(id) = expanded {
            use horizon_protocol::packets::play::{Attack, Serverbound};
            if self
                .native_send_packet(Serverbound::Attack(Attack { id: id as i32 }))
                .is_ok()
            {
                *canceled = true;
            }
        }
    }

    // ------------------------------------------------------------ tooltips

    pub(super) fn meteor_tooltip(&self, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
        if !self.meteor_on("tooltips_enabled") {
            return;
        }
        let gray = 0xFFAA_AAAA;
        if self.meteor_on("tooltips_container_preview") {
            if let Some(data) = stack.data() {
                let contained: Vec<&ItemStack> = data
                    .container
                    .iter()
                    .map(|(_, s)| s)
                    .filter(|s| s.count > 0)
                    .collect();
                if !contained.is_empty() {
                    let max_lines = self.meteor_num("tooltips_max_lines") as usize;
                    let total: u32 = contained.iter().map(|s| s.count).sum();
                    lines.push((
                        Text::literal(format!(
                            "Isi: {} stack, {} item",
                            contained.len(),
                            total
                        )),
                        gray,
                    ));
                    for inner in contained.iter().take(max_lines) {
                        lines.push((
                            Text::literal(format!("  {} x{}", inner.item, inner.count)),
                            gray,
                        ));
                    }
                    if contained.len() > max_lines {
                        lines.push((
                            Text::literal(format!("  … +{} lagi", contained.len() - max_lines)),
                            gray,
                        ));
                    }
                }
            }
        }
        if self.meteor_on("tooltips_food") {
            if let Some(food) = stack
                .data()
                .and_then(|d| d.other("minecraft:food"))
                .and_then(|tag| {
                    let text = format!("{tag:?}");
                    let nutrition = extract_number(&text, "nutrition")?;
                    let saturation = extract_number(&text, "saturation").unwrap_or(0.0);
                    Some(format!(
                        "Food: +{} hunger, +{:.1} saturation",
                        nutrition as i64, saturation
                    ))
                })
            {
                lines.push((Text::literal(food), gray));
            }
        }
        if self.meteor_on("tooltips_durability") && stack.damage > 0 {
            if let Some(info) = self.items().get(&stack.item) {
                if info.max_damage > 0 {
                    let left = info.max_damage.saturating_sub(stack.damage);
                    lines.push((
                        Text::literal(format!("Durability: {left} / {}", info.max_damage)),
                        gray,
                    ));
                }
            }
        }
        if self.meteor_on("tooltips_item_id") {
            lines.push((Text::literal(format!("{} x{}", stack.item, stack.count)), gray));
        }
    }

    // ------------------------------------------------------------ inventory

    /// Keybind sort/steal/dump di screen inventory.
    pub(super) fn meteor_screen_key(
        &self,
        screen_id: &str,
        key: &str,
        repeat: bool,
        canceled: &mut bool,
    ) {
        if screen_id != "inventory" || repeat || !self.meteor_on("inv_enabled") {
            return;
        }
        for (name, action, setting) in [
            ("inventory_sort", rt::InvAction::Sort, "inv_sorting"),
            ("inventory_steal", rt::InvAction::Steal, "inv_steal_dump"),
            ("inventory_dump", rt::InvAction::Dump, "inv_steal_dump"),
        ] {
            if !self.meteor_on(setting) {
                continue;
            }
            let bound = self.native_mod_key(rt::ID, name, "key.keyboard.unknown");
            if bound != "key.keyboard.unknown" && bound == key {
                let delay = self.meteor_num("inv_delay") as u32;
                rt::with_state(|s| s.pending_inv = Some((action, delay)));
                *canceled = true;
                return;
            }
        }
    }

    /// Shift+drag quick-move: mulai drag.
    pub(super) fn meteor_screen_mouse(&self, button: i32, modifiers: u32) {
        if !self.meteor_on("inv_enabled") || !self.meteor_on("inv_mouse_drag") {
            return;
        }
        if button == 0 && modifiers & 1 != 0 {
            let hovered = self.inventory_target().0;
            rt::with_state(|s| {
                s.dragging_shift = true;
                s.drag_visited.clear();
                if let Some(slot) = hovered {
                    s.drag_visited.push(slot);
                }
            });
        }
    }

    /// Shift+drag quick-move: slot yang dilewati di-quick-move.
    pub(super) fn meteor_screen_drag(&self, modifiers: u32) {
        if modifiers & 1 == 0 {
            rt::with_state(|s| {
                s.dragging_shift = false;
                s.drag_visited.clear();
            });
            return;
        }
        if !self.meteor_on("inv_enabled") || !self.meteor_on("inv_mouse_drag") {
            return;
        }
        let Some(slot) = self.inventory_target().0 else {
            return;
        };
        rt::with_state(|s| {
            if s.dragging_shift && !s.drag_visited.contains(&slot) {
                s.drag_visited.push(slot);
                s.queued_quick_move.push(slot);
            }
        });
    }

    fn meteor_storage_slots(&self) -> Vec<usize> {
        self.slots().into_iter().filter(|&s| s >= 300).collect()
    }

    fn meteor_steal_dump(&mut self, steal: bool) {
        let storage = self.meteor_storage_slots();
        if storage.is_empty() {
            return;
        }
        let from: Vec<usize> = if steal {
            storage
        } else {
            (9..36).collect()
        };
        for slot in from {
            if self.slot_mut(slot).is_some() {
                self.menu_click(Some(slot), 0, Input::QuickMove);
            }
        }
    }

    /// Sorting: gabung stack sejenis lalu urutkan per item id, pakai klik
    /// pickup biasa (cursor harus kosong). Section = tempat cursor berada.
    fn meteor_sort(&mut self) {
        if self.carried.is_some() || self.screen != Screen::Inventory {
            return;
        }
        let storage = self.meteor_storage_slots();
        let hovered = self.inventory_target().0;
        let section: Vec<usize> = if hovered.is_some_and(|h| storage.contains(&h)) {
            storage
        } else {
            (9..36).collect()
        };
        if section.len() < 2 {
            return;
        }
        let mut merged: Vec<ItemStack> = Vec::new();
        for &slot in &section {
            let Some(stack) = self.slot_mut(slot).clone() else {
                continue;
            };
            let limit = self
                .items()
                .get(&stack.item)
                .map_or(64, |info| info.max_stack);
            let mut remaining = stack.count;
            for existing in merged.iter_mut() {
                if remaining == 0 {
                    break;
                }
                if existing.same_item_same_components(&stack) {
                    let room = limit.saturating_sub(existing.count);
                    let add = room.min(remaining);
                    existing.count += add;
                    remaining -= add;
                }
            }
            if remaining > 0 {
                merged.push(ItemStack {
                    count: remaining,
                    ..stack
                });
            }
        }
        merged.sort_by(|a, b| a.item.cmp(&b.item).then(b.count.cmp(&a.count)));

        let mut current: Vec<Option<ItemStack>> =
            section.iter().map(|&s| self.slot_mut(s).clone()).collect();
        for (i, want) in merged.iter().enumerate() {
            if i >= section.len() {
                break;
            }
            if current[i].as_ref().is_some_and(|c| {
                c.same_item_same_components(want) && c.count == want.count
            }) {
                continue;
            }
            let Some(src) = (i..section.len()).find(|&j| {
                current[j].as_ref().is_some_and(|c| {
                    c.same_item_same_components(want) && c.count >= want.count
                })
            }) else {
                continue;
            };
            if src == i {
                continue;
            }
            self.menu_click(Some(section[src]), 0, Input::Pickup);
            self.menu_click(Some(section[i]), 0, Input::Pickup);
            if current[i].is_some() {
                self.menu_click(Some(section[src]), 0, Input::Pickup);
            }
            current.swap(i, src);
        }
    }
}

fn extract_number(text: &str, key: &str) -> Option<f64> {
    let at = text.find(key)? + key.len();
    let rest = &text[at..];
    let start = rest.find(|c: char| c.is_ascii_digit() || c == '-')?;
    let num: String = rest[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    num.parse().ok()
}
