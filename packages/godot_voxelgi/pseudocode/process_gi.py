# title-text: listing-process_gi-title
# source: normal-length-quirk
# demo: pixel
def process_gi(pos, vertex, ambient, reflection):
    normal_roughness = fetch_normal_and_roughness(pos)
    normal = normal_roughness.xyz                   # @normal
    if normal.length() > 0.5:                       # @normal
        for i in tag_voxel_gis:
            voxel_gi_compute(i, vertex, normal, reflection)
