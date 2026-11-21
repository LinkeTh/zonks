use super::*;
#[test]
fn port_projection_preserves_legal_alignments_and_resolves_collisions() {
    assert_eq!(ports(&[0.25, 0.75], 0.15, 0.85, 0.1).unwrap(), vec![0.25, 0.75]);
    let ports = ports(&[0.6, 0.4, 0.95], 0.15, 0.85, 0.2).unwrap();
    assert!((ports[0] - 0.4).abs() < 1e-7);
    assert!((ports[1] - 0.6).abs() < 1e-7);
    assert!((ports[2] - 0.85).abs() < 1e-7);
    assert!(ports.windows(2).all(|p| p[1] - p[0] >= 0.2 - EPSILON));
    assert!(super::ports(&[0.5; 8], 0.15, 0.85, 0.2).is_none());
}
