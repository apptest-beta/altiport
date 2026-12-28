//! What makes things sit in their place: the soft shade in corners and under what stands on the ground, shadows that go soft with the distance, and how sharp the picture is.
use bevy::{anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening, light::ShadowFilteringMethod, pbr::{ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel as Level}, prelude::*};
use common::{MainCamera, Quality, Settings, Sun};

/// Half the width of the sun as shadows show it, in the engine's own measure.
const SUN_WIDTH: f32 = 4.0;
pub fn level(q: Quality) -> Option<Level> { match q { Quality::Low => None, Quality::Medium => Some(Level::Low), Quality::High => Some(Level::Medium), Quality::Ultra => Some(Level::High) } }
pub fn finish(settings: Res<Settings>, new: Query<(), Added<MainCamera>>, camera: Query<Entity, With<MainCamera>>, mut commands: Commands) {
    if !settings.is_changed() && new.is_empty() { return }
    for c in &camera {
        let mut c = commands.entity(c);
        match level(settings.shade) { Some(quality_level) => { c.insert(ScreenSpaceAmbientOcclusion { quality_level, radius: 1.6, constant_object_thickness: 0.35 }); } None => { c.remove::<ScreenSpaceAmbientOcclusion>(); } }
        if settings.shade >= Quality::High { c.insert(ContactShadows { linear_steps: if settings.shade == Quality::Ultra { 24 } else { 14 }, thickness: 0.12, length: 0.35 }); } else { c.remove::<ContactShadows>(); }
        c.insert((if settings.soft_shadows { ShadowFilteringMethod::Temporal } else { ShadowFilteringMethod::Gaussian }, ContrastAdaptiveSharpening { enabled: settings.sharpness > 0.01, sharpening_strength: settings.sharpness, denoise: false }));
    }
}
/// The lamp's side of it. Under a high sun a shadow is crisp; low light through much air is broader.
pub fn soften(settings: Res<Settings>, sun: Res<Sun>, mut lamp: Query<&mut DirectionalLight, With<crate::SunLight>>) {
    let wide = settings.soft_shadows.then_some(SUN_WIDTH * (1.0 + 0.6 * (1.0 - sun.height / 25.0).clamp(0.0, 1.0))); let near = settings.shade >= Quality::High;
    for mut l in &mut lamp { if l.contact_shadows_enabled != near || l.soft_shadow_size.is_some() != wide.is_some() || (l.soft_shadow_size.unwrap_or(0.0) - wide.unwrap_or(0.0)).abs() > 0.5 { l.contact_shadows_enabled = near; l.soft_shadow_size = wide } }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn settings_reach_the_camera() {
        let mut a = App::new(); a.init_resource::<Settings>().init_resource::<Sun>().add_systems(Update, (finish, soften)); let c = a.world_mut().spawn(MainCamera).id(); let l = a.world_mut().spawn((crate::SunLight, DirectionalLight::default())).id(); a.update();
        let has = |a: &App| (a.world().get::<ScreenSpaceAmbientOcclusion>(c).is_some(), a.world().get::<ContactShadows>(c).is_some(), a.world().get::<DirectionalLight>(l).unwrap().soft_shadow_size.is_some()); assert_eq!(has(&a), (true, true, true));
        { let mut s = a.world_mut().resource_mut::<Settings>(); s.shade = Quality::Low; s.soft_shadows = false; } a.update(); assert_eq!(has(&a), (false, false, false));
        a.world_mut().resource_mut::<Settings>().shade = Quality::Medium; a.update(); assert_eq!(has(&a), (true, false, false));
    }
}
