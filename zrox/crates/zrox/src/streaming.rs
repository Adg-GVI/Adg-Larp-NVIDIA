//! Asset streaming: asking the game to load a model and keeping it in memory.
//!
//! A request holds the model until it is released. Requests a mod makes with
//! [`Game::request_model`] last until [`Game::release_model`]; the ones Z-ROX makes by itself when a
//! spawn finds its model missing are dropped once the spawn has happened, or after
//! [`AUTO_HOLD_MS`] if it never does.

use alloc::vec::Vec;

use zrox_rt::engine;
use zrox_rt::math::Vec3;

use crate::{Error, Game, Model, Result};

/// How long a request Z-ROX made for a spawn is kept when the spawn doesn't happen.
pub const AUTO_HOLD_MS: u64 = 60_000;

struct Hold {
    hash: u64,
    word: u16,
    /// Asked for by the mod (kept until released), rather than by a spawn.
    explicit: bool,
    since: u64,
    /// When the model was first seen in memory (0 = not yet).
    loaded_at: u64,
}

/// A prop (object) model held with the game's own model hold (round 10): the only request that loads one.
struct PropHold {
    hash: u64,
    hold: engine::ModelHold,
    since: u64,
    /// When it was first seen loaded (0 = not yet).
    loaded_at: u64,
}

/// A ped model requested with one of its own outfits, for a dressed spawn
/// ([`Game::spawn_ped_dressed`]): dropped once the spawn has happened, or [`AUTO_HOLD_MS`] after
/// the spawn last asked for it. A kept one ([`Game::request_model_dressed`], the model the player
/// plays as) stays until it is released: it is what keeps the model's wardrobe in the game.
struct Wear {
    hash: u64,
    /// Kept until released, rather than for one spawn.
    kept: bool,
    /// The outfit asked for (`None`: the game's pick, made once and kept in `id`).
    want: Option<u32>,
    id: engine::OutfitId,
    word: u16,
    /// When a spawn last asked for it.
    since: u64,
}

/// The model requests Z-ROX holds.
#[derive(Default)]
pub(crate) struct Models {
    holds: Vec<Hold>,
    /// Requests of ped models with an outfit, for dressed spawns.
    wears: Vec<Wear>,
    /// Prop models a mod asked for.
    props: Vec<PropHold>,
    /// Streaming objects of the assets a mod requested.
    assets: Vec<u32>,
    /// A streaming focus a mod set: until when, the state Z-ROX wrote, and the state before.
    focus: Option<Focus>,
}

struct Focus {
    until: u64,
    ours: [u8; zrox_rt::layout::game::FOCUS_STATE_SIZE],
    before: [u8; zrox_rt::layout::game::FOCUS_STATE_SIZE],
}

impl Focus {
    /// Puts the game's own focus back, unless the game has changed it since.
    fn restore(self) {
        if engine::streaming_focus_state() == self.ours {
            engine::restore_streaming_focus(self.before);
            crate::log!("streaming focus given back");
        }
    }
}

/// The longest a mod's streaming focus is kept.
pub const FOCUS_MAX_MS: u64 = 5_000;

impl Models {
    pub(crate) fn clear_focus(&mut self) {
        if let Some(focus) = self.focus.take() { focus.restore(); }
    }
    /// Drops the automatic requests that outlived [`AUTO_HOLD_MS`]. Called on every hook call.
    pub(crate) fn service(&mut self, now: u64) {
        if self.focus.as_ref().is_some_and(|f| now >= f.until) {
            if let Some(f) = self.focus.take() {
                f.restore();
            }
        }
        self.holds.retain(|h| {
            if !h.explicit && now.saturating_sub(h.since) >= AUTO_HOLD_MS {
                engine::release_model_request(h.word);
                crate::log!("{}: released the automatic request (no spawn used it)", Model::from_hash(h.hash));
                return false;
            }
            true
        });
        self.wears.retain(|w| {
            if !w.kept && now.saturating_sub(w.since) >= AUTO_HOLD_MS {
                engine::release_model_request(w.word);
                crate::log!("{}: released the request with an outfit (no spawn used it)", Model::from_hash(w.hash));
                return false;
            }
            true
        });
    }

    /// Makes sure `model` (id `id`) is requested with an outfit of its own, `want` or the game's
    /// pick, and returns the outfit's id: the same one each time, until the request is dropped.
    fn wear(&mut self, model: Model, id: u32, want: Option<u32>, now: u64) -> Result<engine::OutfitId> {
        if let Some(w) = self.wears.iter_mut().find(|w| w.hash == model.hash() && w.want == want) {
            w.since = now;
            return Ok(w.id);
        }
        let outfit = match want {
            Some(hash) => engine::ped_model_outfit_id(id, hash),
            None => engine::ped_model_pick_outfit(id),
        }
        .ok_or(Error::Refused("the game has no such outfit for the model"))?;
        let word = engine::request_model_wearing(id, &outfit);
        crate::log!(
            "{model}: requested with outfit {:08x} (id {:08x} {:08x}, request word {word:#06x})",
            outfit[0],
            outfit[1],
            outfit[2]
        );
        if word & zrox_rt::layout::game::model_request::INDEX_MASK == 0 {
            return Err(Error::Refused("model request"));
        }
        self.wears.push(Wear { hash: model.hash(), kept: false, want, id: outfit, word, since: now });
        Ok(outfit)
    }

    /// Drops the requests with an outfit made for `hash`: the kept ones, or the ones made for a
    /// spawn. Returns whether there was one.
    fn release_wears(&mut self, hash: u64, kept: bool) -> bool {
        let before = self.wears.len();
        self.wears.retain(|w| {
            let drop = w.hash == hash && w.kept == kept;
            if drop {
                engine::release_model_request(w.word);
            }
            !drop
        });
        self.wears.len() != before
    }

    /// Keeps the requests with an outfit made for `hash` until they are released.
    pub(crate) fn keep_wears(&mut self, hash: u64) {
        for w in self.wears.iter_mut().filter(|w| w.hash == hash) {
            w.kept = true;
        }
    }

    /// Drops every request with an outfit (when the mod is unloaded).
    pub(crate) fn release_all_wears(&mut self) {
        for w in self.wears.drain(..) {
            engine::release_model_request(w.word);
        }
    }

    /// Gives every prop model hold back (when the mod is unloaded). Returns how many there were.
    pub(crate) fn release_all_props(&mut self) -> usize {
        let n = self.props.len();
        for mut p in self.props.drain(..) {
            engine::model_hold_release(&mut p.hold);
        }
        n
    }

    /// Gives the hold on the prop model `hash` back. Returns whether there was one.
    fn release_prop(&mut self, hash: u64) -> bool {
        let Some(i) = self.props.iter().position(|p| p.hash == hash) else { return false };
        let mut p = self.props.swap_remove(i);
        engine::model_hold_release(&mut p.hold);
        true
    }

    /// Whether the prop model `hash` is held and in memory.
    fn prop_loaded(&mut self, hash: u64) -> bool {
        self.props.iter_mut().find(|p| p.hash == hash).is_some_and(|p| engine::model_hold_loaded(&mut p.hold))
    }

    fn find(&mut self, hash: u64) -> Option<&mut Hold> {
        self.holds.iter_mut().find(|h| h.hash == hash)
    }

    /// Makes sure a request for `model` (id `id`) is held; `explicit` upgrades an automatic one.
    fn hold(&mut self, model: Model, id: u32, explicit: bool, now: u64) -> Result<()> {
        if let Some(h) = self.find(model.hash()) {
            h.explicit |= explicit;
            return Ok(());
        }
        let word = engine::request_model(id);
        crate::log!("{model}: requested (id {id:#x}, request word {word:#06x})");
        if word & zrox_rt::layout::game::model_request::INDEX_MASK == 0 {
            return Err(Error::Refused("model request"));
        }
        self.holds.push(Hold {
            hash: model.hash(),
            word,
            explicit,
            since: now,
            loaded_at: 0,
        });
        Ok(())
    }

    /// Drops the request for `hash`, if Z-ROX holds one. `only_auto` keeps a mod's own request.
    fn release(&mut self, hash: u64, only_auto: bool) -> bool {
        let Some(i) = self.holds.iter().position(|h| h.hash == hash && !(only_auto && h.explicit)) else {
            return false;
        };
        let h = self.holds.swap_remove(i);
        engine::release_model_request(h.word);
        true
    }
}

impl Game<'_> {
    fn model_id(&self, model: Model) -> Result<engine::ModelInfo> {
        engine::lookup_model(model.hash()).ok_or(Error::UnknownModel)
    }

    /// Asks the game to load `model` and keeps it in memory until [`Game::release_model`]. Returns
    /// whether it is loaded already; poll this (or [`Game::is_model_loaded`]) until it is. Asking
    /// again for a model already requested only checks it.
    ///
    /// A model that is neither a ped's nor a vehicle's (a prop) is held with the game's own model hold:
    /// the plain model request never loads one (round 10). Such a model may be one the game has not
    /// registered yet (its definition comes in first), so it is not looked up before it is asked for; it
    /// needs game frames to load, so poll a frame apart at least.
    pub fn request_model(&self, model: Model) -> Result<bool> {
        use zrox_rt::layout::game::archetype::{TYPE_PED, TYPE_VEHICLE};
        let known = engine::lookup_model(model.hash());
        if !known.is_some_and(|i| i.kind == TYPE_PED || i.kind == TYPE_VEHICLE) {
            return self.request_prop_model(model, known.is_some());
        }
        let info = self.model_id(model)?;
        let mut st = self.state.borrow_mut();
        st.models.hold(model, info.id, true, self.now)?;
        let loaded = engine::model_loaded(info.id);
        if loaded {
            if let Some(h) = st.models.find(model.hash()) {
                if h.loaded_at == 0 {
                    h.loaded_at = self.now;
                    crate::log!("{model}: loaded after {} ms", self.now.saturating_sub(h.since));
                }
            }
        }
        Ok(loaded)
    }

    fn request_prop_model(&self, model: Model, known: bool) -> Result<bool> {
        if !engine::model_holds_supported() {
            return Err(if known { Error::Unsupported("loading prop models") } else { Error::UnknownModel });
        }
        let mut st = self.state.borrow_mut();
        let i = match st.models.props.iter().position(|p| p.hash == model.hash()) {
            Some(i) => i,
            None => {
                let hold = engine::model_hold_request(model.hash()).ok_or(Error::UnknownModel)?;
                crate::log!("{model}: prop model held (the game's own model hold; registered already: {known})");
                st.models.props.push(PropHold { hash: model.hash(), hold, since: self.now, loaded_at: 0 });
                st.models.props.len() - 1
            }
        };
        let p = &mut st.models.props[i];
        let loaded = engine::model_hold_loaded(&mut p.hold);
        if loaded && p.loaded_at == 0 {
            p.loaded_at = self.now.max(1);
            crate::log!("{model}: prop model loaded after {} ms", self.now.saturating_sub(p.since));
        }
        Ok(loaded)
    }

    /// Whether `request_model` can load a prop model the game has not registered yet (the game's own model hold
    /// asks for the model's definition file first). Seen in the game in round 10: the set of registered object
    /// models changes with the place (9,421 to 14,393 of 23,320 named ones), and a named prop that was not
    /// registered loaded through the hold in under 3 s.
    pub fn loads_unregistered_prop_models(&self) -> bool {
        engine::model_holds_supported()
    }

    /// Whether the prop model `hash` is held by a mod's request and in memory (for object spawns).
    pub(crate) fn prop_model_held_loaded(&self, hash: u64) -> bool {
        self.state.borrow_mut().models.prop_loaded(hash)
    }

    /// Every ped model the game defines, loaded or not (their names are not known).
    pub fn ped_models(&self) -> Vec<Model> {
        self.models_of_kind(|k| k == zrox_rt::layout::game::archetype::TYPE_PED)
    }

    /// Every ped model whose body is not a human's, as the game's own IS_PED_HUMAN tells (animals),
    /// loaded or not. Read at run time from the game's model records.
    pub fn animal_models(&self) -> Vec<Model> {
        self.ped_models().into_iter().filter(|m| engine::ped_model_is_human(m.hash()) == Some(false)).collect()
    }

    /// Whether a ped model has a human body (the game's IS_PED_HUMAN test on the model). `None` for a
    /// model that is not a ped's or that the game does not have.
    pub fn is_human_model(&self, model: Model) -> Option<bool> {
        engine::ped_model_is_human(model.hash())
    }

    /// Every object (prop) model the game defines: the models that are neither peds nor vehicles.
    pub fn object_models(&self) -> Vec<Model> {
        use zrox_rt::layout::game::archetype::{TYPE_PED, TYPE_VEHICLE};
        self.models_of_kind(|k| k != TYPE_PED && k != TYPE_VEHICLE)
    }

    fn models_of_kind(&self, keep: impl Fn(u8) -> bool) -> Vec<Model> {
        let mut v: Vec<Model> = engine::all_models().into_iter().filter(|&(_, k)| keep(k)).map(|(h, _)| Model::from_hash(h)).collect();
        v.sort();
        v
    }

    /// Whether `model`'s data is in memory (a prop model: whether it is held and in memory).
    pub fn is_model_loaded(&self, model: Model) -> Result<bool> {
        if self.prop_model_held_loaded(model.hash()) {
            return Ok(true);
        }
        Ok(engine::model_loaded(self.model_id(model)?.id))
    }

    /// Releases a model asked for with [`Game::request_model`] or [`Game::request_model_dressed`];
    /// the game may unload it once nothing uses it. `false` if Z-ROX held no request for it.
    pub fn release_model(&self, model: Model) -> bool {
        let mut st = self.state.borrow_mut();
        let plain = st.models.release(model.hash(), false);
        let dressed = st.models.release_wears(model.hash(), true);
        let prop = st.models.release_prop(model.hash());
        plain || dressed || prop
    }

    /// One of the outfits a ped model lists: the game's pick among them (a random one, as for a ped
    /// it spawns by itself), as `(outfit hash, the model's 32-bit hash)`. `None` for a model that is
    /// not a ped's, one that lists no outfit, or a game build without the function. Nothing is
    /// loaded. The 32-bit hash is the one the game's data files know a character by (the outfit
    /// list, the wardrobes); the 64-bit one [`Model`] holds is in none of them. Seen: Mandy's
    /// outfit id carried d7c0cdff, her hash in the outfit list.
    pub fn model_outfit(&self, model: Model) -> Option<(u32, u32)> {
        let info = self.model_id(model).ok()?;
        if info.kind != zrox_rt::layout::game::archetype::TYPE_PED || !engine::ped_outfits_supported() {
            return None;
        }
        engine::ped_model_pick_outfit(info.id).map(|id| (id[0], id[1]))
    }

    /// Every outfit the game's data lists for a ped model, in the game's order, as `(outfit hash, the
    /// game's own pick may choose it)`. Empty for a model that is not a ped's, one without outfits, or a
    /// game build without the function. Read from the game at run time; nothing is loaded.
    pub fn model_outfits(&self, model: Model) -> Vec<(u32, bool)> {
        match self.model_id(model) {
            Ok(info) if info.kind == zrox_rt::layout::game::archetype::TYPE_PED => {
                engine::ped_model_outfit_list(model.hash()).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    /// Asks the game to load a ped model together with one of its own outfits (`outfit`, by the
    /// hash in the model's outfit list, or with `None` the game's pick) and keeps both in memory
    /// until [`Game::release_model`]. Returns whether they are loaded already; poll until they are.
    ///
    /// Besides a faster [`Game::spawn_ped_dressed`] (same `outfit`), this is what keeps the
    /// model's wardrobe in the game: the game only knows a character's own items (the head, the
    /// eyes, its clothes) while a ped wears one of the model's outfits or a request like this one
    /// is held. Without either, [`crate::appearance::Outfit::add`] refuses those items, and a ped
    /// that wears them in an outfit a mod put together loses them a few seconds later.
    pub fn request_model_dressed(&self, model: Model, outfit: Option<u32>) -> Result<bool> {
        let info = self.model_id(model)?;
        if info.kind != zrox_rt::layout::game::archetype::TYPE_PED {
            return Err(Error::WrongModelKind);
        }
        if !engine::ped_outfits_supported() {
            return Err(Error::Unsupported("ped model outfits"));
        }
        let mut st = self.state.borrow_mut();
        let id = st.models.wear(model, info.id, outfit, self.now)?;
        st.models.keep_wears(model.hash());
        Ok(engine::ped_model_outfit_loaded(info.id, &id))
    }

    /// For spawns: `Ok(())` once the model of `info` is loaded; otherwise requests it (held until
    /// the spawn happens) and returns [`Error::ModelStreaming`], which makes Z-ROX retry the action.
    pub(crate) fn ensure_loaded(&self, model: Model, info: engine::ModelInfo) -> Result<()> {
        if engine::model_loaded(info.id) {
            return Ok(());
        }
        self.state.borrow_mut().models.hold(model, info.id, false, self.now)?;
        Err(Error::ModelStreaming)
    }

    /// After a spawn: drops the automatic request for `model`, if Z-ROX made one.
    pub(crate) fn spawned(&self, model: Model) {
        let mut st = self.state.borrow_mut();
        st.models.release(model.hash(), true);
        st.models.release_wears(model.hash(), false);
    }

    /// Keeps the request with an outfit a dressed spawn of `model` made, and with it the model's
    /// wardrobe, until [`Game::release_model`].
    pub(crate) fn keep_wardrobe(&self, model: Model) {
        self.state.borrow_mut().models.keep_wears(model.hash());
    }

    /// For dressed ped spawns: the id of the outfit to create the ped in, once the model and that
    /// outfit (`want`, or the game's pick among the model's own) are in memory; until then the
    /// model is requested with the outfit and [`Error::ModelStreaming`] makes Z-ROX retry the
    /// action. [`Error::Unsupported`] on a game build without the outfit functions,
    /// [`Error::Refused`] for a model without outfits (or without the one asked for).
    pub(crate) fn ensure_loaded_wearing(&self, model: Model, info: engine::ModelInfo, want: Option<u32>) -> Result<engine::OutfitId> {
        if !engine::ped_outfits_supported() {
            return Err(Error::Unsupported("ped model outfits"));
        }
        let outfit = self.state.borrow_mut().models.wear(model, info.id, want, self.now)?;
        if engine::ped_model_outfit_loaded(info.id, &outfit) {
            Ok(outfit)
        } else {
            Err(Error::ModelStreaming)
        }
    }
}

/// A named asset the game streams: an animation dictionary, a particle effect asset or a texture
/// dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Asset {
    kind: AssetKind,
    hash: u64,
}

/// Which store an [`Asset`] is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AssetKind {
    AnimDict,
    ParticleAsset,
    /// Texture dictionaries, by 64-bit name hash (the game's 64-bit name hash function is not
    /// known, so by hash only).
    TextureDict,
}

impl Asset {
    /// An animation dictionary, by name (hashed like the game's names).
    pub fn anim_dict(name: &str) -> Self {
        Self::anim_dict_hash(zrox_rt::hash::joaat(name))
    }
    pub const fn anim_dict_hash(hash: u32) -> Self {
        Self { kind: AssetKind::AnimDict, hash: hash as u64 }
    }
    /// A particle effect asset, by name.
    pub fn particle_asset(name: &str) -> Self {
        Self::particle_asset_hash(zrox_rt::hash::joaat(name))
    }
    pub const fn particle_asset_hash(hash: u32) -> Self {
        Self { kind: AssetKind::ParticleAsset, hash: hash as u64 }
    }
    /// A texture dictionary, by its 64-bit name hash.
    pub const fn texture_dict_hash(hash: u64) -> Self {
        Self { kind: AssetKind::TextureDict, hash }
    }
    pub const fn kind(self) -> AssetKind {
        self.kind
    }
    /// The name hash (32-bit for animation dictionaries and particle assets).
    pub const fn hash(self) -> u64 {
        self.hash
    }

    fn store(self) -> engine::AssetStore {
        store_of(self.kind)
    }

    fn object(self) -> Result<u32> {
        self.store().object(self.hash).ok_or(Error::NotFound)
    }
}

fn store_of(kind: AssetKind) -> engine::AssetStore {
    match kind {
        AssetKind::AnimDict => engine::AssetStore::AnimDicts,
        AssetKind::ParticleAsset => engine::AssetStore::ParticleAssets,
        AssetKind::TextureDict => engine::AssetStore::TextureDicts,
    }
}

impl core::fmt::Display for Asset {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let k = match self.kind {
            AssetKind::AnimDict => "anim dict",
            AssetKind::ParticleAsset => "particle asset",
            AssetKind::TextureDict => "texture dict",
        };
        write!(f, "{k} {:#010x}", self.hash)
    }
}

impl Models {
    fn asset_held(&self, object: u32) -> bool {
        self.assets.contains(&object)
    }
}

impl Game<'_> {
    /// Whether the game has the asset (loaded or not).
    pub fn asset_exists(&self, asset: Asset) -> bool {
        asset.object().is_ok()
    }

    /// Every asset of a kind the game has, by name hash.
    pub fn assets(&self, kind: AssetKind) -> Vec<Asset> {
        store_of(kind).names().into_iter().map(|hash| Asset { kind, hash }).collect()
    }

    /// Asks the game to load an asset and keeps it in memory until [`Game::release_asset`].
    /// Returns whether it is loaded already; poll until it is. [`Error::NotFound`] if the game has
    /// no such asset.
    pub fn request_asset(&self, asset: Asset) -> Result<bool> {
        let object = asset.object()?;
        let mut st = self.state.borrow_mut();
        if !st.models.asset_held(object) {
            engine::request_streaming_object(object);
            st.models.assets.push(object);
            crate::log!("{asset}: requested (object {object:#x})");
        }
        Ok(engine::streaming_object_loaded(object))
    }

    /// Whether an asset is in memory.
    pub fn is_asset_loaded(&self, asset: Asset) -> Result<bool> {
        Ok(engine::streaming_object_loaded(asset.object()?))
    }

    /// Releases an asset asked for with [`Game::request_asset`]. `false` if Z-ROX held none.
    pub fn release_asset(&self, asset: Asset) -> bool {
        let Ok(object) = asset.object() else { return false };
        let mut st = self.state.borrow_mut();
        let Some(i) = st.models.assets.iter().position(|&o| o == object) else { return false };
        st.models.assets.swap_remove(i);
        engine::release_streaming_object(object);
        true
    }
}

impl Game<'_> {
    pub(crate) fn track_focus(&self, hold_ms: u64, apply: impl FnOnce()) {
        let mut st = self.state.borrow_mut();
        // Keep the focus that was there before ours (the game sets its own at times).
        let before = match st.models.focus.take() {
            Some(f) => f.before,
            None => engine::streaming_focus_state(),
        };
        apply();
        let ours = engine::streaming_focus_state();
        st.models.focus = Some(Focus { until: self.now + hold_ms.min(FOCUS_MAX_MS), ours, before });
    }

    /// Makes the world (map, collision, population) stream around `at` instead of around the
    /// player for at most `hold_ms` (capped at [`FOCUS_MAX_MS`]), e.g. just before a teleport;
    /// Z-ROX then puts back the focus that was there before (the player's, or one the game set),
    /// unless the game changed it meanwhile. `None` puts it back at once.
    ///
    /// Experimental: while the focus is far from the player the area around the player can
    /// stream out; keep it short and clear it as soon as the target area is in.
    pub fn set_streaming_focus(&self, at: Option<Vec3>, hold_ms: u64) -> Result<()> {
        match at {
            Some(p) if !p.is_finite() => return Err(Error::InvalidArgument("position must be finite")),
            Some(p) => {
                self.track_focus(hold_ms, || engine::set_streaming_focus(p, Vec3::new(0.0, 0.0, 0.0)));
                crate::log!("streaming focus at ({:.1}, {:.1}, {:.1}) for {} ms", p.x, p.y, p.z, hold_ms.min(FOCUS_MAX_MS));
            }
            None => {
                if let Some(f) = self.state.borrow_mut().models.focus.take() {
                    f.restore();
                }
            }
        }
        Ok(())
    }

    /// Asks the game to load the collision at `at` (a one-shot request; repeat it while waiting,
    /// e.g. until [`Player::teleport`](crate::Ped::teleport) can find the ground).
    pub fn request_collision_at(&self, at: Vec3) -> Result<()> {
        if !at.is_finite() {
            return Err(Error::InvalidArgument("position must be finite"));
        }
        engine::request_collision_at(at);
        Ok(())
    }
}
