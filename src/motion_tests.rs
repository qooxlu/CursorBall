use super::*;
#[test]
fn physics_and_stop() {
    for hz in [60, 144, 160, 240] {
        let mut c = Config::default();
        c.motion.physics_motion_blur = true;
        let mut p = Point(200.0, 300.0);
        let mut m = Motion::new(p, 1.0, Shape::Arrow);
        let mut count = 0;
        let mut max = 0.0f32;
        let mut t = 1.0;
        for i in 0..hz / 4 {
            t += 1.0 / hz as f64;
            if hz < 120 || i % 3 != 2 {
                p.0 += 2100.0 / hz as f32 * if hz < 120 { 1.0 } else { 1.5 };
                m.sample(p, t);
            }
            let f = m.step(t, 1.5, &c, true, Shape::Arrow);
            if let Some(n) = f.trail.last() {
                count += 1;
                max = max.max((n.p - p).len());
            }
        }
        assert!(count >= hz / 8 && max >= 45.0);
        for _ in 0..hz * 2 / 5 {
            t += 1.0 / hz as f64;
            m.step(t, 1.5, &c, true, Shape::Arrow);
        }
        assert!(m.step(t, 1.5, &c, true, Shape::Arrow).trail.is_empty());
    }
}
#[test]
fn shake() {
    let mut c = Config::default();
    c.behavior.shake_to_locate = true;
    let mut m = Motion::new(Point(500.0, 500.0), 1.0, Shape::Arrow);
    let mut peak = 1.0f32;
    let mut f = Frame::default();
    for i in 0..328 {
        let t = 1.0 + (i + 1) as f64 / 120.0;
        if i < 48 {
            m.sample(Point(500.0 + (i as f32 * 0.65).sin() * 140.0, 500.0), t);
        }
        f = m.step(t, 1.0, &c, true, Shape::Arrow);
        peak = peak.max(f.scale);
    }
    assert!(peak > 1.8 && f.idle && f.scale == 1.0);
}
#[test]
fn grip() {
    for hz in [60, 144, 240] {
        for click_pulse in [true, false] {
            let mut c = Config::default();
            c.effects.click_pulse = click_pulse;
            let p = Point(100.0, 100.0);
            let mut m = Motion::new(p, 0.0, Shape::Grab);
            let mut ripple = false;
            for i in 0..hz {
                let down = i < hz / 16 || (hz / 4..hz * 3 / 4).contains(&i);
                if m.down != down {
                    m.button(down, p, i as f64 / hz as f64);
                }
                let f = m.step(
                    (i + 1) as f64 / hz as f64,
                    1.0,
                    &c,
                    true,
                    if down { Shape::Grabbing } else { Shape::Grab },
                );
                assert_eq!(f.scale, 1.0);
                assert_eq!(f.morph, 0.0);
                ripple |= f.pulse > 0.0;
            }
            assert_eq!(ripple, click_pulse);
            let mut m = Motion::new(p, 0.0, Shape::Arrow);
            m.button(true, p, 0.0);
            assert_eq!(
                m.step(1.0 / hz as f64, 1.0, &c, true, Shape::Arrow).scale < 1.0,
                click_pulse
            );
        }
    }
}
#[test]
fn particles() {
    for hz in [60, 144, 240] {
        for dpi in [1.0, 1.5, 2.0] {
            let mut c = Config::default();
            let mut p = Point(-1200.0, 0.0);
            let mut m = Motion::new(p, 0.0, Shape::Arrow);
            let mut t = 0.0;
            let mut f = Frame::default();
            for i in 0..hz * 3 / 2 {
                t += 1.0 / hz as f64;
                p.0 += if i < hz / 2 { 180.0 } else { 2500.0 } * dpi / hz as f32;
                m.sample(p, t);
                f = m.step(t, dpi, &c, true, Shape::Arrow);
                if i < hz / 2 {
                    assert!(f.sparks.is_empty())
                }
                assert!(f.sparks.len() <= MAX_SPARKS);
                for (n, d) in &f.sparks {
                    assert!(
                        d.0 < 0.0
                            && d.1.abs() < 0.01
                            && n.p.0 <= p.0
                            && n.p.1.abs() <= 1.05 * c.trail.width * dpi
                            && (0.0..=1.0).contains(&n.alpha)
                    );
                    assert!(
                        (f.bounds.0..=f.bounds.2).contains(&n.p.0)
                            && (f.bounds.1..=f.bounds.3).contains(&n.p.1)
                    );
                }
            }
            let (before, a) = f.sparks.last().unwrap();
            let stop = m.step(t + 1.0 / hz as f64, dpi, &c, true, Shape::Arrow);
            let (after, b) = stop.sparks.last().unwrap();
            assert!(
                !stop.idle
                    && after.p.0 < before.p.0
                    && b.0.abs() < a.0.abs()
                    && after.alpha < before.alpha
            );
            assert!(
                m.step(t + 0.3, dpi, &c, true, Shape::Arrow)
                    .sparks
                    .is_empty()
            );
            c.effects.spark_particles = false;
            assert!(
                m.step(t + 0.4, dpi, &c, true, Shape::Arrow)
                    .sparks
                    .is_empty()
            );
        }
    }
}
