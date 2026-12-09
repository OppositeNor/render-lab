# title-text: listing-query-title
# source: weights
# demo: room
# dispatch-text: listing-query-dispatch
def irradiance(x, n, wo):
    total, weights = 0, 0
    for probe in cage(x):  # @cage
        v = x - probe.center + (n + wo) * bias / 2  # @bias @@math
        w = max(0, dot(normalize(probe.center - x), n))  # @backface @@math
        mean, mean_sq = probe.distances(v)  # @moments @@read
        variance = max(mean_sq - mean * mean, min_variance)
        if length(v) > mean + mean_bias:  # @chebyshev
            w *= variance / (variance + (length(v) - mean - mean_bias) ** 2)  # @@math
        w = max(w, 1e-6) * trilinear(x, probe)  # @trilinear @@math
        e = probe.irradiance(n)  # @@read
        if luminance(e) < 0.05 * white:  # @crush
            e *= luminance(e) / (0.05 * white)  # @@math
        total += w * e
        weights += w
    return total / weights  # @result @@math
