"""由原始資料產生約 3,000 個歐亞與北非地區，寫到 data/regions/。說明見 docs/REGIONS.md。

用法：
  python pipeline/fetch_sources.py
  pip install -r pipeline/requirements.txt
  python pipeline/make_regions.py [輸出目錄]
"""

import json
import sys
from pathlib import Path

import h5py
import numpy as np
import rasterio
import shapefile
import topojson
from rasterio import features
from rasterio.transform import Affine
from rasterio.windows import Window
from scipy import ndimage
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components, dijkstra
from scipy.spatial import cKDTree
from shapely.geometry import shape

ROOT = Path(__file__).resolve().parent.parent
RAW = ROOT / "data/raw"

# 以下常數都是 assumed，理由見 docs/REGIONS.md
TARGET = 2830  # 平均負擔的分母；分割與島嶼會讓實際區數略多，約 3,000
WEIGHT_BY_POPULATION = 0.6  # 切分時看人口的比重，其餘看面積
DENSITY_FULL = 1.0  # 每平方公里達到這個人口，面積才全額計入
EMPTY_LAND_WEIGHT = 0.15
MIN_ISLAND_KM2 = 1000
MIN_ISLAND_POPULATION = 5000
HILLS_RELIEF = 200  # 格內高差（公尺）
MOUNTAIN_RELIEF = 600
FARMED_SHARE = 0.03  # 耕地比例達此值，就不算草原或沙漠
SETTLED_DENSITY = 10  # 每平方公里達到這個人口，也不算草原或沙漠
STEPPE_RATIO = 1.5  # 降水低於柯本乾燥門檻的幾倍算草原；柯本原定義是 1，會漏掉森林草原帶
DESERT_EDGE_KM = 150  # 切分時跨越沙漠邊緣的額外阻力，使河谷與沙漠分開
DESERT_COST = 2.0
RIVER_COST = 0.5
SEA_COST = 0.25
EMBARK_COST = 50
SEA_LIMIT_KM = 800
ICE_LATITUDE = 66
OCCUPANCY = 0.6  # 起始人口占承載量的比例
FORAGER_DENSITY = 0.02  # 每平方公里的最低承載量
ZONES = 60
IDENTITIES = 120

# 範圍：5 弧分格，西經 18 度至東經 191.5 度，北緯 76 度至南緯 11 度
CELL = 1 / 12
WEST, EAST, NORTH, SOUTH = -18.0, 191.5, 76.0, -11.0
ROWS, COLS = round((NORTH - SOUTH) / CELL), round((EAST - WEST) / CELL)
TOP, LEFT = round((90 - NORTH) / CELL), round((WEST + 180) / CELL)
LAT = NORTH - (np.arange(ROWS) + 0.5) * CELL
LON = WEST + (np.arange(COLS) + 0.5) * CELL
EARTH_KM = 6371.0
AREA = np.repeat((EARTH_KM**2 * np.radians(CELL)
                  * (np.sin(np.radians(LAT + CELL / 2)) - np.sin(np.radians(LAT - CELL / 2))))[:, None],
                 COLS, axis=1)
TERRAIN = ["plain", "hills", "mountain", "steppe", "desert"]


def window(grid, factor=1):
    """從全球格網取出範圍，跨越 180 度經線。"""
    cols = np.arange(LEFT * factor, (LEFT + COLS) * factor) % grid.shape[1]
    return grid[TOP * factor:(TOP + ROWS) * factor][:, cols]


def hyde(name):
    """HYDE 在 -1000 年與 0 年的值；海洋為 NaN。"""
    with h5py.File(RAW / f"hyde-3.3/{name}.nc") as f:
        years = np.round(f["time"][:] / 365).astype(int) + 1
        layers = [window(f[name][int(np.flatnonzero(years == y)[0])]).astype(float) for y in (-1000, 0)]
    return [np.where(v < 0, np.nan, v) for v in layers]


def relief():
    """每格的平均海拔、高差，以及地形造成的步行成本倍率。"""
    path = RAW / "etopo-2022/ETOPO_2022_v1_60s_N90W180_surface.tif"
    with rasterio.open(path) as f:
        top, height, left, width = TOP * 5, ROWS * 5, LEFT * 5, COLS * 5
        wrap = f.width - left
        dem = np.hstack([f.read(1, window=Window(left, top, wrap, height)),
                         f.read(1, window=Window(0, top, width - wrap, height))])
    dem = np.maximum(dem, 0)
    step = EARTH_KM * 1000 * np.radians(1 / 60)
    dy, dx = np.gradient(dem)
    lat = NORTH - (np.arange(height) + 0.5) / 60
    slope = np.hypot(dy / step, dx / (step * np.cos(np.radians(lat))[:, None]))
    # Tobler (1993) 步行速度：6 exp(-3.5 |坡度 + 0.05|)，取上坡與下坡的平均耗時，以平地為 1
    cost = (np.exp(3.5 * (slope + 0.05)) + np.exp(3.5 * np.abs(slope - 0.05))) / (2 * np.exp(3.5 * 0.05))
    blocks = lambda a: a.reshape(ROWS, 5, COLS, 5)
    d = blocks(dem)
    return d.mean((1, 3)), d.max((1, 3)) - d.min((1, 3)), blocks(cost).mean((1, 3))


def aridity():
    """0 濕潤、1 草原、2 沙漠。依柯本 B 類的乾燥門檻，用前 1050 年與前 50 年的平均。"""
    with h5py.File(RAW / "climate-mean/Beyer2020_annual_vars_v1.2.2.nc") as f:
        times = f["time"][:].tolist()
        pick = [times.index(-3000), times.index(-2000)]
        values = {}
        for name in ("bio01", "bio12", "bio18", "bio19"):
            v = f[name][pick].astype(float)
            values[name] = np.where(v < -1e30, np.nan, v).mean(0)
        lat, lon = f["latitude"][:], f["longitude"][:]
    # 海岸附近缺值的格子，取最近的有值格子
    missing = np.isnan(values["bio12"])
    near = ndimage.distance_transform_edt(missing, return_distances=False, return_indices=True)
    r = np.clip(np.round((LAT - lat[0]) * 2).astype(int), 0, len(lat) - 1)
    c = np.round(((LON - lon[0]) % 360) * 2).astype(int) % len(lon)
    t, p, warm, cold = (v[tuple(near)][np.ix_(r, c)] for v in values.values())
    summer = warm / np.maximum(warm + cold, 1e-9)
    threshold = 20 * t + np.select([summer > 0.7, summer < 0.3], [280, 0], 140)
    return (p < threshold * STEPPE_RATIO).astype(int) + (p < threshold / 2)


def burn(name, keep):
    """把 Natural Earth 圖層畫到格網上。"""
    shapes = []
    with shapefile.Reader(str(RAW / f"natural-earth/{name}.zip")) as reader:
        for item in reader.iterShapeRecords():
            if keep(item.record) and item.shape.points:
                shapes.append(item.shape.__geo_interface__)
    grid = np.zeros((ROWS, COLS), np.uint8)
    for shift in (0, 360):
        transform = Affine(CELL, 0, WEST - shift, 0, -CELL, NORTH)
        lines = "rivers" in name
        grid |= features.rasterize(shapes, (ROWS, COLS), transform=transform, all_touched=lines, dtype=np.uint8)
    return grid.astype(bool)


def grid_graph(mask, cost, river=None, desert=None):
    """格網八方向的圖。回傳兩端格子與距離成本。"""
    ids = np.arange(ROWS * COLS).reshape(ROWS, COLS)
    height = EARTH_KM * np.radians(CELL)
    width = height * np.cos(np.radians(LAT))
    out = []
    for dr, dc in ((0, 1), (1, 0), (1, 1), (1, -1)):
        a = (slice(0, ROWS - dr), slice(max(0, -dc), COLS - max(0, dc)))
        b = (slice(dr, ROWS), slice(max(0, dc), COLS + min(0, dc)))
        ok = mask[a] & mask[b]
        km = np.hypot(dr * height, dc * width[a[0]])[:, None]
        w = km * (cost[a] + cost[b]) / 2
        if river is not None:
            w = np.where(river[a] & river[b], w * RIVER_COST, w)
        if desert is not None:
            w = np.where(desert[a] != desert[b], w + DESERT_EDGE_KM, w)
        out.append((ids[a][ok], ids[b][ok], np.broadcast_to(w, ok.shape)[ok]))
    return [np.concatenate(v) for v in zip(*out)]


class Graph:
    """只含有效格子的圖，可由多個起點同時擴張。"""

    def __init__(self, mask, cost, river=None, desert=None):
        self.cells = np.flatnonzero(mask)
        self.index = np.full(mask.size, -1)
        self.index[self.cells] = np.arange(len(self.cells))
        a, b, self.w = grid_graph(mask, cost, river, desert)
        self.a, self.b = self.index[a], self.index[b]
        self.all = self.matrix(slice(None))

    def matrix(self, keep):
        n = len(self.cells)
        return coo_matrix((self.w[keep], (self.a[keep], self.b[keep])), (n, n)).tocsr()

    @staticmethod
    def spread(matrix, seeds, limit=np.inf):
        d, _, source = dijkstra(matrix, directed=False, indices=seeds, min_only=True,
                                return_predecessors=True, limit=limit)
        return d, source


def segment(graph, component, weight):
    """依權重放種子並擴張，反覆分割過重的地區、合併過輕的地區。"""
    n = len(graph.cells)
    mean = weight.sum() / TARGET
    rng = np.random.default_rng(500)
    per_component = np.bincount(component, weight)
    seeds = []
    order = np.argsort(component, kind="stable")
    for c, cells in enumerate(np.split(order, np.cumsum(np.bincount(component))[:-1])):
        k = max(1, round(per_component[c] / mean))
        # 依格子順序做系統抽樣，使種子密度與權重成正比
        steps = np.cumsum(weight[cells])
        at = (np.arange(k) + rng.random(k)) / k * steps[-1]
        seeds.append(cells[np.minimum(np.searchsorted(steps, at), len(cells) - 1)])
    seeds = np.unique(np.concatenate(seeds))
    rows, cols = np.divmod(graph.cells, COLS)
    lat, lon = np.radians(LAT[rows]), np.radians(LON[cols])
    xyz = np.stack([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon), np.sin(lat)], 1)

    for round_number in range(16):
        _, source = Graph.spread(graph.all, seeds)
        label = np.searchsorted(seeds, source)
        k = len(seeds)
        load = np.bincount(label, weight, k) / mean
        if round_number == 15:
            return label, k
        # 新種子取加權重心最近的格子
        center = np.stack([np.bincount(label, weight * xyz[:, i], k) for i in range(3)], 1)
        center /= np.linalg.norm(center, axis=1)[:, None]
        far = ((xyz - center[label]) ** 2).sum(1)
        by = np.lexsort((np.arange(n), far, label))
        first = np.searchsorted(label[by], np.arange(k))
        keep = by[first]
        size = np.bincount(component[seeds], minlength=len(per_component))
        # 最後三輪只移動，不增減
        if round_number < 12:
            light = np.flatnonzero(load < 0.4)
            drop = [i for i in light if size[component[seeds[i]]] > 1]
            drop = [i for i in drop if rng.random() < 0.5]
            heavy = np.flatnonzero(load > 1.8)
            last = np.append(first[1:], n) - 1
            # 過重的地區在最遠處加一個種子
            extra = by[last[heavy]]
            keep = np.concatenate([np.delete(keep, drop), extra])
        seeds = np.unique(keep)


def farthest(count, first, distance, attraction):
    """最遠點取樣：每次選離現有中心最遠、又較有人煙的地區。回傳每個地區所屬的中心。"""
    best = distance(first)
    label = np.zeros(len(best), int)
    for k in range(1, count):
        d = distance(int(np.argmax(best * attraction)))
        closer = d < best
        best[closer], label[closer] = d[closer], k
    return label


def project(lat, lon):
    """蘭伯特等面積投影，中心北緯 40 度、東經 75 度；單位公里，y 向下。"""
    p, l, p0 = np.radians(lat), np.radians(np.asarray(lon) - 75), np.radians(40)
    k = np.sqrt(2 / (1 + np.sin(p0) * np.sin(p) + np.cos(p0) * np.cos(p) * np.cos(l)))
    return (EARTH_KM * k * np.cos(p) * np.sin(l),
            -EARTH_KM * k * (np.cos(p0) * np.sin(p) - np.sin(p0) * np.cos(p) * np.cos(l)))


def cheapest(a, b, cost, kind):
    """每一對地區只留最便宜的路線。"""
    lo, hi = np.minimum(a, b), np.maximum(a, b)
    order = np.lexsort((kind, cost, hi, lo))
    lo, hi, cost, kind = lo[order], hi[order], cost[order], kind[order]
    first = np.append(True, (lo[1:] != lo[:-1]) | (hi[1:] != hi[:-1]))
    return lo[first], hi[first], cost[first], kind[first]


def main(out):
    before, after = hyde("population")
    farm = sum(hyde("cropland")) / 2
    hyde_land = ~np.isnan(before)
    before, after, farm = (np.nan_to_num(v) for v in (before, after, farm))
    people = np.sqrt(before * after)
    elevation, height, slope_cost = relief()
    dry = aridity()
    dry[(farm / AREA >= FARMED_SHARE) | (people / AREA >= SETTLED_DENSITY)] = 0
    lake = burn("ne_10m_lakes", lambda r: r["featurecla"] != "Reservoir")
    river = burn("ne_10m_rivers_lake_centerlines", lambda r: r["featurecla"] != "Canal" and r["scalerank"] <= 7)
    print("資料已讀入", flush=True)

    lat, lon = np.meshgrid(LAT, LON, indexing="ij")
    africa_south = (lat < 12) & (lon < 51.5)
    atlantic = (lat > 60) & (lon < -12)
    land = hyde_land & ~africa_south & ~atlantic & ~(lake & (people == 0))
    parts, count = ndimage.label(land, np.ones((3, 3)))
    index = np.arange(count + 1)
    area = ndimage.sum(AREA, parts, index)
    crowd = ndimage.sum(people, parts, index)
    middle = np.array(ndimage.mean(lon, parts, index)), np.array(ndimage.mean(lat, parts, index))
    keep = (area >= MIN_ISLAND_KM2) | (crowd >= MIN_ISLAND_POPULATION)
    keep &= ~((middle[0] > 132) & (middle[1] < 6))  # 新幾內亞與太平洋島嶼
    keep &= ~((middle[1] > ICE_LATITUDE) & (crowd < MIN_ISLAND_POPULATION) & (area < 1e6))  # 北極海島嶼，沒有航線可達
    keep[0] = False
    main_land = keep[parts]
    print(f"陸塊 {count}，保留 {keep.sum()}；捨去人口 {crowd[~keep][1:].sum():.0f}", flush=True)

    cost = slope_cost * np.where(dry == 2, DESERT_COST, 1.0)
    graph = Graph(main_land, cost, desert=dry == 2)
    cells = graph.cells
    flat = lambda a: a.ravel()[cells]
    density = flat(people) / flat(AREA)
    inhabited = np.clip(np.sqrt(density / DENSITY_FULL), EMPTY_LAND_WEIGHT, 1) * flat(AREA)
    weight = (WEIGHT_BY_POPULATION * flat(people) / flat(people).sum()
              + (1 - WEIGHT_BY_POPULATION) * inhabited / inhabited.sum())
    _, component = connected_components(graph.all, directed=False)
    label, k = segment(graph, component, weight)
    print(f"{len(cells)} 格切成 {k} 區", flush=True)

    # 由北到南、由西到東編號
    total = lambda v: np.bincount(label, v, k)
    size = total(flat(AREA))
    mean_lat, mean_lon = total(flat(AREA) * flat(lat)) / size, total(flat(AREA) * flat(lon)) / size
    order = np.lexsort((mean_lon, -np.round(mean_lat)))
    rank = np.empty(k, int)
    rank[order] = np.arange(k)
    label = rank[label]
    size = total(flat(AREA))

    # 中心：人口最多的格子；同分時取離重心最近的
    mean_lat, mean_lon = total(flat(AREA) * flat(lat)) / size, total(flat(AREA) * flat(lon)) / size
    off = (flat(lat) - mean_lat[label]) ** 2 + (flat(lon) - mean_lon[label]) ** 2
    by = np.lexsort((off, -flat(people), label))
    seat = by[np.searchsorted(label[by], np.arange(k))]

    # 陸路與河流：從各區中心走到邊界，再走到鄰區中心
    walk = Graph(main_land, cost, river)
    inside = label[walk.a] == label[walk.b]
    reach, _ = Graph.spread(walk.matrix(inside), seat)
    a, b, w = walk.a[~inside], walk.b[~inside], walk.w[~inside]
    wet = flat(river)
    routes = [(label[a], label[b], reach[a] + w + reach[b], np.where(wet[a] & wet[b], 1, 0))]

    # 海路：從每個沿岸海格向外擴張，相遇處即為航線
    label_grid = np.full(ROWS * COLS, -1)
    label_grid[cells] = label
    reach_grid = np.full(ROWS * COLS, np.inf)
    reach_grid[cells] = reach
    sea = Graph(~hyde_land & (lat <= ICE_LATITUDE), np.ones((ROWS, COLS)))
    port_cost = np.full(len(sea.cells), np.inf)
    port = np.full(len(sea.cells), -1)
    r, c = np.divmod(sea.cells, COLS)
    for dr in (-1, 0, 1):
        for dc in (-1, 0, 1):
            near = np.clip(r + dr, 0, ROWS - 1) * COLS + np.clip(c + dc, 0, COLS - 1)
            better = reach_grid[near] < port_cost
            port_cost[better], port[better] = reach_grid[near][better], label_grid[near][better]
    ports = np.flatnonzero(port >= 0)
    far, source = Graph.spread(sea.all, ports)
    ok = (source[sea.a] >= 0) & (source[sea.b] >= 0)
    a, b, w = sea.a[ok], sea.b[ok], sea.w[ok]
    pa, pb = source[a], source[b]
    km = far[a] + w + far[b]
    ok = (port[pa] != port[pb])
    a, b, km, pa, pb = a[ok], b[ok], km[ok], pa[ok], pb[ok]
    sailing = km * SEA_COST + EMBARK_COST + port_cost[pa] + port_cost[pb]
    near = km <= SEA_LIMIT_KM
    routes.append((port[pa][near], port[pb][near], sailing[near], np.full(near.sum(), 2)))
    joined = lambda: cheapest(*(np.concatenate(v) for v in zip(*routes)))
    ea, eb, ec, ek = joined()
    pieces, group = connected_components(coo_matrix((np.ones(len(ea)), (ea, eb)), (k, k)), directed=False)
    if pieces > 1:
        # 仍不相連的島嶼，只補上通往外界最短的航線
        print(f"補航線前有 {pieces} 塊", flush=True)
        for i in np.argsort(sailing, kind="stable"):
            x, y = port[pa[i]], port[pb[i]]
            if group[x] != group[y]:
                routes.append(tuple(np.array([v]) for v in (x, y, sailing[i], 2)))
                group[group == group[x]] = group[y]
        ea, eb, ec, ek = joined()
        pieces, group = connected_components(coo_matrix((np.ones(len(ea)), (ea, eb)), (k, k)), directed=False)
    if pieces > 1:
        lost = [f"北緯 {mean_lat[group == g].mean():.0f} 東經 {mean_lon[group == g].mean():.0f}" for g in range(pieces)]
        raise SystemExit(f"仍有 {pieces} 塊互不相連：{lost}")
    ec = np.maximum(np.round(ec), 1).astype(int)

    start = {n: total(flat(v)) for n, v in dict(low=before, high=after).items()}
    population = np.sqrt(start["low"] * start["high"])
    farmed = total(flat(farm)) / size
    # 地形以人口加權：看居民住在哪裡，而不是看空地
    mass = flat(people) + flat(AREA) * 1e-3
    share = lambda v: total(mass * v) / total(mass)
    rough, desert, steppe = share(flat(height)), share(flat(dry) == 2), share(flat(dry) == 1)
    kind = np.select([rough >= MOUNTAIN_RELIEF, desert >= 0.5, desert + steppe >= 0.5, rough >= HILLS_RELIEF],
                     [2, 4, 3, 1], 0)
    has_river = np.bincount(label, wet, k) > 0
    coast = np.zeros(k, bool)
    coast[port[ports]] = True

    seat_lat, seat_lon = flat(lat)[seat], flat(lon)[seat]
    x, y = project(seat_lat, seat_lon)
    first = int(np.argmax(population))
    pull = (population + 1000) ** 0.2
    point = np.stack([np.cos(np.radians(seat_lat)) * np.cos(np.radians(seat_lon)),
                      np.cos(np.radians(seat_lat)) * np.sin(np.radians(seat_lon)),
                      np.sin(np.radians(seat_lat))], 1)
    zone = farthest(ZONES, first, lambda i: np.linalg.norm(point - point[i], axis=1), pull)
    network = coo_matrix((ec, (ea, eb)), (k, k)).tocsr()
    identity = farthest(IDENTITIES, first, lambda i: dijkstra(network, directed=False, indices=i), pull)

    height_mean = np.round(total(flat(AREA) * flat(elevation)) / size).astype(int)
    regions = []
    for i in range(k):
        capacity = max(population[i] / OCCUPANCY, size[i] * FORAGER_DENSITY, 100)
        regions.append({
            "id": i + 1, "x": round(x[i]), "y": round(y[i]),
            "lat": round(float(seat_lat[i]), 2), "lon": round((float(seat_lon[i]) + 180) % 360 - 180, 2),
            "area_km2": round(size[i]), "terrain": TERRAIN[kind[i]],
            "coast": bool(coast[i]), "river": bool(has_river[i]), "zone": int(zone[i]),
            "elevation": int(height_mean[i]),
            "base_land": round(capacity), "population": round(population[i]),
            "population_low": round(min(start["low"][i], start["high"][i])),
            "population_high": round(max(start["low"][i], start["high"][i])),
            "cropland_share": round(float(farmed[i]), 4),
            "agriculture": "1.0", "identity": int(identity[i]), "loyalty": "0.5",
        })
    kinds = ["land", "river", "sea"]
    edges = [[int(p) + 1, int(q) + 1, int(c), kinds[t]] for p, q, c, t in zip(ea, eb, ec, ek)]

    out.mkdir(parents=True, exist_ok=True)
    line = lambda v: json.dumps(v, ensure_ascii=False, separators=(",", ":"))
    text = ('{\n"zones":%d,\n"regions":[\n%s\n],\n"edges":[\n%s\n]\n}\n'
            % (ZONES, ",\n".join(map(line, regions)), ",\n".join(map(line, edges))))
    (out / "regions.json").write_text(text, encoding="utf-8")
    write_shapes(label_grid.reshape(ROWS, COLS), out / "shapes.json")
    print(f"完成：{k} 區、{len(edges)} 條路線、起始人口 {population.sum() / 1e6:.1f} 百萬")


def write_shapes(grid, path):
    """地區外框，TopoJSON，座標與 regions.json 的 x、y 相同。"""
    pieces = {}
    transform = Affine(CELL, 0, WEST, 0, -CELL, NORTH)
    for geometry, value in features.shapes(grid.astype(np.int32), grid >= 0, 4, transform):
        pieces.setdefault(int(value), []).append(geometry["coordinates"])

    def move(ring):
        lon, lat = np.array(ring).T
        return [[round(float(a), 1), round(float(b), 1)] for a, b in zip(*project(lat, lon))]

    items = [{"type": "Feature", "id": i + 1, "properties": {},
              "geometry": {"type": "MultiPolygon", "coordinates": [[move(r) for r in p] for p in polygons]}}
             for i, polygons in sorted(pieces.items())]
    topology = topojson.Topology({"type": "FeatureCollection", "features": items}, prequantize=False,
                                 toposimplify=8, topoquantize=10000, shared_coords=True)
    path.write_text(json.dumps(json.loads(topology.to_json()), separators=(",", ":")) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main(Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "data/regions")
