# title-text: listing-query-title
# source: weights
# demo: room
# dispatch-text: listing-query-dispatch
def irradiance(x, n, wo):
    total, weights = 0, 0
    for probe in cage(x):  # @cage
        v = x - probe.center + (n + 3 * wo) * bias  # @bias @@math
        w = ((dot(normalize(probe.center - x), n) + 1) / 2) ** 2 + 0.2  # @backface @@math
        mean, mean_sq = probe.distances(v)  # @moments @@read
        variance = abs(mean * mean - mean_sq)
        if length(v) > mean:  # @chebyshev
            w *= (variance / (variance + (length(v) - mean) ** 2)) ** 3  # @@math
        w = max(w, 1e-6)
        if w < 0.2:  # @crush
            w *= w * w / 0.04  # @@math
        w *= trilinear(x, probe)  # @trilinear @@math
        total += w * sqrt(probe.irradiance(n))  # @@read
        weights += w
    return pi * (total / weights) ** 2  # @result @@math
