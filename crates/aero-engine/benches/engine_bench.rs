use aero_engine::css::CssParser;
use aero_engine::html::HtmlParser;
use aero_engine::{render_html_to_surface, style};
use criterion::{black_box, criterion_group, criterion_main, Criterion};

const SAMPLE_HTML: &str = r#"<!doctype html><html><head><style>
    body { margin: 0; font-family: sans-serif; background: #f8fafc; }
    .bar { display: flex; gap: 12px; padding: 16px; background: #0f172a; color: #fff; }
    .grid { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 16px; padding: 20px; }
    .card { background: #ffffff; border: 1px solid #cbd5e1; padding: 16px; border-radius: 8px; }
</style></head><body>
    <div class="bar"><span>Aero</span><span>Docs</span><span>Bench</span></div>
    <div class="grid">
        <div class="card">Card 1</div>
        <div class="card">Card 2</div>
        <div class="card">Card 3</div>
    </div>
</body></html>"#;

fn bench_html_parse(c: &mut Criterion) {
    c.bench_function("html_parse_sample", |b| {
        b.iter(|| HtmlParser::parse(black_box(SAMPLE_HTML)))
    });
}

fn bench_css_and_style(c: &mut Criterion) {
    let parsed = HtmlParser::parse(SAMPLE_HTML);
    let css_src = ".bar { display: flex; gap: 12px; } .card { color: #111827; padding: 16px; }";
    c.bench_function("css_parse_and_style_tree", |b| {
        b.iter(|| {
            let sheet = CssParser::parse(black_box(css_src));
            style::build_style_tree(black_box(&parsed), &sheet, None)
        })
    });
}

fn bench_render_720p(c: &mut Criterion) {
    let mut surface = vec![0u32; 1280 * 720];
    c.bench_function("render_html_to_surface_1280x720", |b| {
        b.iter(|| render_html_to_surface(black_box(SAMPLE_HTML), &mut surface, 1280, 720, 0.0))
    });
}

criterion_group!(
    benches,
    bench_html_parse,
    bench_css_and_style,
    bench_render_720p
);
criterion_main!(benches);
