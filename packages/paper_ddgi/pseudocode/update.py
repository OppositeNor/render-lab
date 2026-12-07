# title-text: listing-update-title
# source: eq1
# demo: room
# dispatch-text: listing-update-dispatch
def blend_irradiance(probe, surfels):
    for texel in probe.irradiance_texels:  # @texel
        sum, weights = 0, 0
        for s in surfels:  # @rays
            w = max(0, dot(texel.direction, s.ray))  # @weight @@math
            sum += w * s.radiance  # @@math
            weights += w
        if weights > 0:  # @blend
            texel.value = lerp(sum / weights, texel.value, hysteresis)  # @@write


def blend_distances(probe, surfels):
    for texel in probe.distance_texels:  # @dtexel
        sum, weights = (0, 0), 0
        for s in surfels:
            w = max(0, dot(texel.direction, s.ray)) ** sharpness  # @lobe @@math
            if w < 0.001:
                continue
            d = max_distance if s.missed else min(s.distance, max_distance)  # @distance
            sum += w * (d, d * d)  # @@math
            weights += w
        if weights > 0:
            texel.moments = lerp(sum / weights, texel.moments, hysteresis)  # @@write
