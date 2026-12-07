# title-text: listing-frame-title
# source: frame-steps
# demo: room
# dispatch-text: listing-frame-dispatch
def update_probes(probes, last_atlas):
    rotation = random_rotation()  # @rotate
    for probe in probes:  # @trace
        for i in range(n):
            ray = rotation * spherical_fibonacci(i, n)  # @@math
            surfels[probe][i] = trace(probe.center, ray)  # @@write
    for probe in probes:  # @shade
        for s in surfels[probe]:
            s.radiance = shade(s.position, s.normal, probe.center, last_atlas)  # @@read
    for probe in probes:  # @update
        blend_irradiance(probe, surfels[probe])  # @@write
        blend_distances(probe, surfels[probe])  # @@write
    fill_gutters(atlas)  # @gutters
    return atlas
