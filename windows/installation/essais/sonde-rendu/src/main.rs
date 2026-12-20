//! Sonde FR-132 : fenêtre egui minimale (texte, champ de saisie) rendue en glow ou en wgpu,
//! pour mesurer ce que le pilote NVIDIA injecte selon le rendu. Rendu par NOTE36_ESSAI_RENDU
//! (glow | wgpu) ; back-end wgpu par WGPU_BACKEND (dx12 | vulkan | gl) et WGPU_POWER_PREF ;
//! NOTE36_ESSAI_CPU=1 : adaptateur logiciel (WARP). Écrit la première image sur la sortie
//! d'erreur et se ferme après NOTE36_FERMER_APRES secondes (30 par défaut).
use std::time::{Duration, Instant};

fn main() -> eframe::Result {
    let debut = Instant::now();
    let rendu = std::env::var("NOTE36_ESSAI_RENDU").unwrap_or_else(|_| "glow".into());
    let fermer = std::env::var("NOTE36_FERMER_APRES")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(30.0);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([700.0, 500.0])
            .with_decorations(false),
        renderer: if rendu == "wgpu" {
            eframe::Renderer::Wgpu
        } else {
            eframe::Renderer::Glow
        },
        wgpu_options: options_wgpu(),
        ..Default::default()
    };
    eframe::run_native(
        "Sonde rendu",
        options,
        Box::new(move |_| {
            Ok(Box::new(Sonde {
                debut,
                fermer: Duration::from_secs_f64(fermer),
                texte: "Bonjour".into(),
                premiere: false,
            }))
        }),
    )
}

use eframe::{egui, egui_wgpu};

struct Sonde {
    debut: Instant,
    fermer: Duration,
    texte: String,
    premiere: bool,
}

impl eframe::App for Sonde {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Sonde de rendu");
            if let Some(info) = frame.wgpu_render_state() {
                ui.label(format!("wgpu : {:?}", info.adapter.get_info()));
            } else {
                ui.label("glow");
            }
            ui.text_edit_multiline(&mut self.texte);
        });
        if !self.premiere {
            self.premiere = true;
            eprintln!(
                "sonde : première image en {} ms",
                self.debut.elapsed().as_millis()
            );
            if let Some(info) = frame.wgpu_render_state() {
                eprintln!("sonde : adaptateur {:?}", info.adapter.get_info());
            }
        }
        let e = self.debut.elapsed();
        if e >= self.fermer {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint_after(self.fermer - e);
        }
    }
}

/// NOTE36_ESSAI_CPU=1 : adaptateur logiciel (WARP sous DX12) au lieu de la carte.
fn options_wgpu() -> egui_wgpu::WgpuConfiguration {
    let mut config = egui_wgpu::WgpuConfiguration::default();
    if std::env::var_os("NOTE36_ESSAI_CPU").is_some()
        && let egui_wgpu::WgpuSetup::CreateNew(ref mut nouveau) = config.wgpu_setup
    {
        nouveau.native_adapter_selector = Some(std::sync::Arc::new(
            |adaptateurs: &[wgpu::Adapter], _surface: Option<&wgpu::Surface<'_>>| {
                adaptateurs
                    .iter()
                    .find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu)
                    .cloned()
                    .ok_or_else(|| "aucun adaptateur logiciel".to_owned())
            },
        ));
    }
    config
}
