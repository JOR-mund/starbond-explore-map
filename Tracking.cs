using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;

namespace StarbondMap
{
    internal struct Similarity
    {
        internal readonly double A, B, X, Y;
        internal Similarity(double a, double b, double x, double y) { A = a; B = b; X = x; Y = y; }
        internal static readonly Similarity Identity = new Similarity(1, 0, 0, 0);
        internal double Scale { get { return Math.Sqrt(A * A + B * B); } }
        internal double Angle { get { return Math.Atan2(B, A); } }

        internal double? MapHeading(double? heading)
        {
            return heading.HasValue ? Math.IEEERemainder(heading.Value + Angle, 2 * Math.PI) : (double?)null;
        }

        internal PointF Apply(PointF point)
        {
            return new PointF((float)(A * point.X - B * point.Y + X), (float)(B * point.X + A * point.Y + Y));
        }

        internal PointF Unapply(PointF point)
        {
            double dx = point.X - X, dy = point.Y - Y, divisor = A * A + B * B;
            return new PointF((float)((A * dx + B * dy) / divisor), (float)((A * dy - B * dx) / divisor));
        }

        internal Similarity After(Similarity inner)
        {
            return new Similarity(A * inner.A - B * inner.B, B * inner.A + A * inner.B,
                A * inner.X - B * inner.Y + X, B * inner.X + A * inner.Y + Y);
        }

        internal static Similarity At(double scale, double angle, PointF source, PointF target)
        {
            double a = scale * Math.Cos(angle), b = scale * Math.Sin(angle);
            return new Similarity(a, b, target.X - a * source.X + b * source.Y, target.Y - b * source.X - a * source.Y);
        }

        internal static double Distance(PointF first, PointF second)
        {
            double dx = first.X - second.X, dy = first.Y - second.Y;
            return Math.Sqrt(dx * dx + dy * dy);
        }

        internal static Similarity Fit(IList<Landmark> pairs)
        {
            double sx = pairs.Average(p => p.From.X), sy = pairs.Average(p => p.From.Y);
            double tx = pairs.Average(p => p.To.X), ty = pairs.Average(p => p.To.Y);
            double along = 0, across = 0, norm = 0;
            foreach (Landmark pair in pairs)
            {
                double dx = pair.From.X - sx, dy = pair.From.Y - sy, ex = pair.To.X - tx, ey = pair.To.Y - ty;
                along += dx * ex + dy * ey;
                across += dx * ey - dy * ex;
                norm += dx * dx + dy * dy;
            }
            if (norm <= 0) return new Similarity();
            double a = along / norm, b = across / norm;
            return new Similarity(a, b, tx - a * sx + b * sy, ty - b * sx - a * sy);
        }
    }

    internal struct Landmark
    {
        internal readonly PointF From, To;
        internal Landmark(PointF from, PointF to) { From = from; To = to; }
    }

    internal static class Calibration
    {
        internal static string TryFit(IList<Landmark> pairs, Size mapSize, out Similarity fit)
        {
            fit = new Similarity();
            if (pairs.Count < 2) return "请先标记至少两对共同的固定地标。";
            if (pairs.Any(p => !MiniFrame.Inside(p.From, 78) || !InsideMap(p.To, mapSize)))
                return "地标需位于小地图内圈和 Wiki 底图上。";
            for (int i = 0; i < pairs.Count; i++)
                for (int j = 0; j < i; j++)
                    if (Similarity.Distance(pairs[i].From, pairs[j].From) < 23 || Similarity.Distance(pairs[i].To, pairs[j].To) < 12)
                        return "地标间距不足，请选相距更远的两个固定地标。";
            Similarity candidate = Similarity.Fit(pairs);
            if (candidate.Scale < .25 || candidate.Scale > 18 || !InsideMap(candidate.Apply(MiniFrame.Center), mapSize) ||
                pairs.Any(p => Similarity.Distance(candidate.Apply(p.From), p.To) / candidate.Scale > 5))
                return "地标不一致，请核对地图、地标顺序和位置。";
            fit = candidate;
            return null;
        }

        internal static bool InsideMap(PointF p, Size size)
        {
            return p.X >= 0 && p.Y >= 0 && p.X < size.Width && p.Y < size.Height;
        }
    }

    internal sealed class MiniFrame
    {
        internal const int Size = 186;
        internal static readonly PointF Center = new PointF(92.5f, 92.5f);
        internal readonly byte[] Bgr, Gray, IconBrightness;
        internal readonly long Tick;
        internal readonly int CaptureGeometry;
        internal readonly ulong ImageHash, MiniHash;
        internal readonly bool Usable, LoadingScreen;
        internal readonly double? PlayerHeading;

        internal MiniFrame(byte[] bgr, long tick, bool loadingScreen = false, int captureGeometry = 0)
        {
            Bgr = bgr;
            Tick = tick;
            CaptureGeometry = captureGeometry;
            LoadingScreen = loadingScreen;
            Gray = Pixels.Gray(bgr);
            IconBrightness = new byte[Gray.Length];
            ulong imageHash = 14695981039346656037UL;
            for (int p = 0, i = 0; p < IconBrightness.Length; p++, i += 3)
            {
                int blue = bgr[i], green = bgr[i + 1], red = bgr[i + 2];
                IconBrightness[p] = (byte)Math.Min(blue, Math.Min(green, red));
                imageHash = Pixels.Hash(imageHash, (uint)(blue | green << 8 | red << 16));
            }
            ImageHash = imageHash;
            ulong terrainHash;
            Usable = HasTerrain(Gray, Size, out terrainHash) && !LoadingScreen;
            MiniHash = terrainHash;
            PlayerHeading = Usable ? PlayerGlyph.Measure(Bgr) : null;
        }

        internal static bool HasTerrain(byte[] gray, int size, out ulong hash)
        {
            int count = 0, sum = 0, square = 0, gradients = 0;
            hash = 14695981039346656037UL;
            int border = (size - Size) / 2 + 24;
            double center = (size - 1) / 2.0;
            for (int y = border; y < size - border; y += 2)
                for (int x = border; x < size - border; x += 2)
                {
                    double dx = x - center, dy = y - center;
                    double radiusSquared = dx * dx + dy * dy;
                    if (radiusSquared < 18 * 18 || radiusSquared > 69 * 69) continue;
                    int index = y * size + x;
                    int value = gray[index];
                    hash = Pixels.Hash(hash, (uint)(gray[index] | gray[index + 1] << 8 | gray[index + size] << 16));
                    count++;
                    sum += value;
                    square += value * value;
                    gradients += Math.Abs(value - gray[index + 2]) + Math.Abs(value - gray[index + size * 2]);
                }
            double mean = (double)sum / count;
            return mean > 9 && mean < 247 && (double)square / count - mean * mean > 95 && gradients > count * 5;
        }

        internal static bool Inside(PointF p, double radius) { return Similarity.Distance(p, Center) < radius; }

        internal Bitmap Preview()
        {
            var bitmap = new Bitmap(Size, Size, PixelFormat.Format24bppRgb);
            BitmapData pixels = bitmap.LockBits(new Rectangle(0, 0, Size, Size), ImageLockMode.WriteOnly, PixelFormat.Format24bppRgb);
            try
            {
                for (int y = 0; y < Size; y++) Marshal.Copy(Bgr, y * Size * 3, IntPtr.Add(pixels.Scan0, pixels.Stride * y), Size * 3);
            }
            finally { bitmap.UnlockBits(pixels); }
            return bitmap;
        }
    }

    internal static class PlayerGlyph
    {
        internal static double? Measure(byte[] bgr)
        {
            const int radius = 14, side = 2 * radius + 1;
            int left = (int)MiniFrame.Center.X - radius, top = (int)MiniFrame.Center.Y - radius;
            double cx = MiniFrame.Center.X - left, cy = MiniFrame.Center.Y - top;
            var gold = new bool[side * side];
            for (int y = 0; y < side; y++)
                for (int x = 0; x < side; x++)
                {
                    double dx = x - cx, dy = y - cy;
                    if (dx * dx + dy * dy > radius * radius) continue;
                    int i = ((top + y) * MiniFrame.Size + left + x) * 3;
                    int b = bgr[i], g = bgr[i + 1], r = bgr[i + 2];
                    gold[y * side + x] = r >= 185 && g >= 125 && r - g >= 7 && g - b >= 31 && r - b >= 50;
                }

            var pixels = new int[side * side];
            int bestCount = 0;
            double? result = null;
            for (int seed = 0; seed < gold.Length; seed++)
            {
                if (!gold[seed]) continue;
                gold[seed] = false;
                pixels[0] = seed;
                int count = 1, minX = side, maxX = 0, minY = side, maxY = 0;
                double nearest = double.PositiveInfinity, sumX = 0, sumY = 0;
                for (int scan = 0; scan < count; scan++)
                {
                    int x = pixels[scan] % side, y = pixels[scan] / side;
                    minX = Math.Min(minX, x); maxX = Math.Max(maxX, x);
                    minY = Math.Min(minY, y); maxY = Math.Max(maxY, y);
                    double dx = x - cx, dy = y - cy;
                    sumX += dx; sumY += dy;
                    nearest = Math.Min(nearest, dx * dx + dy * dy);
                    for (int j = Math.Max(0, y - 1); j <= Math.Min(side - 1, y + 1); j++)
                        for (int i = Math.Max(0, x - 1); i <= Math.Min(side - 1, x + 1); i++)
                        {
                            int neighbor = j * side + i;
                            if (!gold[neighbor]) continue;
                            gold[neighbor] = false;
                            pixels[count++] = neighbor;
                        }
                }
                int width = maxX - minX + 1, height = maxY - minY + 1;
                double meanX = sumX / count, meanY = sumY / count;
                if (count <= bestCount || count < 25 || count > 115 || nearest > 10 ||
                    Math.Min(width, height) < 5 || Math.Max(width, height) > 22) continue;

                // 用金色连通块的长轴估计角度。只有投影两端能分出尖尾时才报告朝向。
                double xx = 0, xy = 0, yy = 0;
                for (int i = 0; i < count; i++)
                {
                    double dx = pixels[i] % side - cx - meanX, dy = pixels[i] / side - cy - meanY;
                    xx += dx * dx; xy += dx * dy; yy += dy * dy;
                }
                double spread = Math.Sqrt((xx - yy) * (xx - yy) + 4 * xy * xy);
                if (xx + yy + spread < 1.22 * (xx + yy - spread)) continue;
                double angle = .5 * Math.Atan2(2 * xy, xx - yy);
                double axisX = Math.Cos(angle), axisY = Math.Sin(angle);
                double front = 0, back = 0;
                double leftEdge = 0, rightEdge = 0;
                for (int i = 0; i < count; i++)
                {
                    double dx = pixels[i] % side - cx - meanX, dy = pixels[i] / side - cy - meanY;
                    double projection = dx * axisX + dy * axisY;
                    front = Math.Max(front, projection);
                    back = Math.Max(back, -projection);
                    double lateral = dy * axisX - dx * axisY;
                    leftEdge = Math.Min(leftEdge, lateral);
                    rightEdge = Math.Max(rightEdge, lateral);
                }
                if (Math.Abs(front - back) < .75 || Math.Max(front, back) < 5) continue;
                // 排除接近实心矩形的图块，边缘一个毛刺便能让它的长轴失去对称性。
                if (count > .80 * (front + back + 1) * (rightEdge - leftEdge + 1)) continue;
                double sideOfTip = front >= back ? 1 : -1;
                double tipThreshold = Math.Max(front, back) - 1.05;
                double tipX = 0, tipY = 0;
                for (int i = 0; i < count; i++)
                {
                    double dx = pixels[i] % side - cx, dy = pixels[i] / side - cy;
                    if (sideOfTip * ((dx - meanX) * axisX + (dy - meanY) * axisY) < tipThreshold) continue;
                    tipX += dx;
                    tipY += dy;
                }
                // 主轴只用于确定尖尾。最终方向取圆心到箭尖，保留游戏图标自身的不对称。
                bestCount = count;
                result = Math.Atan2(tipY, tipX);
            }
            return result;
        }
    }

    internal static class Pixels
    {
        internal static byte[] ReadBgr(Bitmap bitmap)
        {
            int rowLength = bitmap.Width * 3;
            var bytes = new byte[rowLength * bitmap.Height];
            BitmapData data = bitmap.LockBits(new Rectangle(0, 0, bitmap.Width, bitmap.Height), ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
            try
            {
                for (int y = 0; y < bitmap.Height; y++) Marshal.Copy(IntPtr.Add(data.Scan0, y * data.Stride), bytes, y * rowLength, rowLength);
            }
            finally { bitmap.UnlockBits(data); }
            return bytes;
        }

        internal static byte[] Gray(byte[] bgr)
        {
            var gray = new byte[bgr.Length / 3];
            for (int p = 0, i = 0; p < gray.Length; p++, i += 3)
                gray[p] = (byte)((29 * bgr[i] + 150 * bgr[i + 1] + 77 * bgr[i + 2] + 128) >> 8);
            return gray;
        }

        internal static byte[] TerrainContrast(byte[] bgr)
        {
            var contrast = new byte[bgr.Length / 3];
            for (int p = 0, i = 0; p < contrast.Length; p++, i += 3)
                contrast[p] = (byte)Math.Max(0, Math.Min(255, 128 + 2 * (bgr[i + 2] - bgr[i])));
            return contrast;
        }

        internal static ulong Hash(ulong hash, uint value) { return unchecked((hash ^ value) * 1099511628211UL); }

        internal static double Correlation(int n, double sumX, double sumY, double squareX, double squareY, double product)
        {
            if (n < 2) return -1;
            double px = squareX - sumX * sumX / n, py = squareY - sumY * sumY / n;
            if (px < n * 12 || py < n * 12) return -1;
            return (product - sumX * sumY / n) / Math.Sqrt(px * py);
        }
    }

    internal static class FrameMatcher
    {
        private const int Search = 24;
        private const int PatchRadius = 6;
        private static readonly int[] PatchOffsets = (
            from y in new[] { -6, -4, -2, 0, 2, 4, 6 }
            from x in new[] { -6, -4, -2, 0, 2, 4, 6 }
            select y * MiniFrame.Size + x).ToArray();

        internal static Similarity? Find(MiniFrame previous, MiniFrame next)
        {
            if (!previous.Usable || !next.Usable) return null;
            if (previous.MiniHash == next.MiniHash) return Similarity.Identity;
            return Find(previous, next, 17) ?? Find(previous, next, 13);
        }

        private static Similarity? Find(MiniFrame previous, MiniFrame next, int step)
        {
            var matches = new List<Landmark>();
            for (int y = 31; y < 160; y += step)
                for (int x = 31; x < 160; x += step)
                {
                    var point = new PointF(x, y);
                    if (!MiniFrame.Inside(point, 65) || MiniFrame.Inside(point, 23)) continue;
                    PointF? at = FindBlock(previous.Gray, next.Gray, x, y);
                    if (at.HasValue) matches.Add(new Landmark(at.Value, point));
                }
            return Consensus(matches);
        }

        private static PointF? FindBlock(byte[] earlier, byte[] current, int originX, int originY)
        {
            const int side = MiniFrame.Size;
            int start = originY * side + originX;
            int sum = 0, square = 0;
            var patch = new byte[PatchOffsets.Length];
            for (int i = 0; i < patch.Length; i++)
            {
                int value = patch[i] = earlier[start + PatchOffsets[i]];
                sum += value;
                square += value * value;
            }
            if (square - (double)sum * sum / patch.Length < patch.Length * 58) return null;
            int bestX = originX, bestY = originY;
            double best = -.99, rival = -.99;
            for (int y = originY - Search; y <= originY + Search; y += 2)
                for (int x = originX - Search; x <= originX + Search; x += 2)
                {
                    var candidate = new PointF(x, y);
                    if (!MiniFrame.Inside(candidate, 72) || MiniFrame.Inside(candidate, 21)) continue;
                    double score = Compare(patch, sum, square, current, y * side + x);
                    if (score > best)
                    {
                        if (Math.Abs(x - bestX) + Math.Abs(y - bestY) >= 7) rival = best;
                        best = score;
                        bestX = x;
                        bestY = y;
                    }
                    else if (Math.Abs(x - bestX) + Math.Abs(y - bestY) >= 7 && score > rival) rival = score;
                }
            int coarseX = bestX, coarseY = bestY;
            for (int y = coarseY - 1; y <= coarseY + 1; y++)
                for (int x = coarseX - 1; x <= coarseX + 1; x++)
                {
                    if (!MiniFrame.Inside(new PointF(x, y), 73) || x < PatchRadius || y < PatchRadius ||
                        x >= side - PatchRadius || y >= side - PatchRadius) continue;
                    double score = Compare(patch, sum, square, current, y * side + x);
                    if (score > best) { best = score; bestX = x; bestY = y; }
                }
            return best >= .84 && best - rival >= .044 ? new PointF(bestX, bestY) : (PointF?)null;
        }

        private static double Compare(byte[] patch, int sum, int square, byte[] target, int start)
        {
            int sumY = 0, squareY = 0, product = 0;
            for (int i = 0; i < patch.Length; i++)
            {
                int value = target[start + PatchOffsets[i]];
                sumY += value;
                squareY += value * value;
                product += patch[i] * value;
            }
            return Pixels.Correlation(patch.Length, sum, sumY, square, squareY, product);
        }

        private static Similarity? Consensus(List<Landmark> matches)
        {
            if (matches.Count < 8) return null;
            var pairs = new Landmark[2];
            int maxCount = 0;
            var best = new Similarity();
            for (int i = 0; i < matches.Count; i++)
                for (int j = 0; j < i; j++)
                {
                    pairs[0] = matches[i];
                    pairs[1] = matches[j];
                    if (Similarity.Distance(pairs[0].From, pairs[1].From) < 25) continue;
                    Similarity model = Similarity.Fit(pairs);
                    if (model.Scale < .95 || model.Scale > 1.05 || Math.Abs(model.Angle) > .24) continue;
                    int count = matches.Count(p => Similarity.Distance(model.Apply(p.From), p.To) <= 1.7);
                    if (count > maxCount) { maxCount = count; best = model; }
                }
            if (maxCount < Math.Max(8, matches.Count * .66)) return null;
            List<Landmark> inliers = matches.Where(p => Similarity.Distance(best.Apply(p.From), p.To) <= 1.7).ToList();
            if (inliers.Max(p => p.From.X) - inliers.Min(p => p.From.X) < 48 ||
                inliers.Max(p => p.From.Y) - inliers.Min(p => p.From.Y) < 48) return null;
            Similarity fit = Similarity.Fit(inliers);
            PointF center = fit.Apply(MiniFrame.Center);
            if (fit.Scale < .972 || fit.Scale > 1.028 || Similarity.Distance(center, MiniFrame.Center) > Search + 2) return null;
            return Similarity.At(1, fit.Angle, MiniFrame.Center, center);
        }
    }

    internal sealed class GrayRaster
    {
        internal readonly int Width, Height;
        internal readonly double WorldPerPixel;
        internal readonly byte[] Gray;
        internal readonly GrayRaster Terrain;

        internal GrayRaster(int width, int height, double worldPerPixel, byte[] gray, GrayRaster terrain = null)
        {
            Width = width; Height = height; WorldPerPixel = worldPerPixel; Gray = gray; Terrain = terrain;
        }

        internal static GrayRaster FromBitmap(Bitmap bitmap, double worldPerPixel)
        {
            byte[] pixels = Pixels.ReadBgr(bitmap);
            var terrain = new GrayRaster(bitmap.Width, bitmap.Height, worldPerPixel, Pixels.TerrainContrast(pixels));
            return new GrayRaster(bitmap.Width, bitmap.Height, worldPerPixel, Pixels.Gray(pixels), terrain);
        }

        internal GrayRaster Reduce(int factor)
        {
            if (factor <= 1) return this;
            var result = new byte[Width / factor * (Height / factor)];
            int width = Width / factor, height = Height / factor;
            for (int y = 0; y < height; y++)
                for (int x = 0; x < width; x++)
                {
                    int sum = 0;
                    for (int dy = 0; dy < factor; dy++)
                        for (int dx = 0; dx < factor; dx++) sum += Gray[(y * factor + dy) * Width + x * factor + dx];
                    result[y * width + x] = (byte)(sum / (factor * factor));
                }
            return new GrayRaster(width, height, WorldPerPixel * factor, result);
        }

        internal double Sample(double x, double y)
        {
            int left = (int)x, top = (int)y;
            double fx = x - left, fy = y - top;
            int i = top * Width + left;
            return (Gray[i] * (1 - fx) + Gray[i + 1] * fx) * (1 - fy) +
                (Gray[i + Width] * (1 - fx) + Gray[i + Width + 1] * fx) * fy;
        }
    }

    internal sealed class AbsoluteMatch
    {
        internal readonly Similarity Transform;
        internal readonly double Score, Margin;
        internal AbsoluteMatch(Similarity transform, double score, double margin) { Transform = transform; Score = score; Margin = margin; }
    }

    internal static class AbsoluteMatcher
    {
        private const double CrossChannelFloor = .55;
        private static readonly double[] NearNorth = { -.20, 0, .20 };
        private static readonly double[] FullCircle = Enumerable.Range(0, 24).Select(i => i * Math.PI / 12).ToArray();

        private struct Sample
        {
            internal double X, Y, Gray;
            internal int Quadrant;
        }

        private struct Candidate
        {
            internal double X, Y, Scale, Angle, Score;
        }

        internal static AbsoluteMatch Find(MiniFrame frame, GrayRaster reference, PointF? anchor, double radius, CancellationToken stop)
        {
            if (!frame.Usable) return null;
            AbsoluteMatch match = FindChannel(frame, reference, frame.Gray, null, anchor, radius, stop);
            if (reference.Terrain == null || (match != null && match.Score >= .86)) return match;
            // 游戏场景的光影会透过小地图，红蓝色差更能保留道路、水面和草地的轮廓。
            byte[] contrast = Pixels.TerrainContrast(frame.Bgr);
            AbsoluteMatch terrain = FindChannel(frame, reference.Terrain, contrast, reference, anchor, radius, stop);
            if (terrain != null && (match == null || terrain.Score >= .90)) return terrain;

            bool[] overlay = BlueOverlayMask(frame);
            if (match != null && TerrainSupports(frame, reference.Terrain, contrast, overlay, match.Transform)) return match;
            if (terrain != null) return terrain;
            return overlay == null ? null : FindChannel(frame, reference.Terrain, contrast, reference, anchor, radius, stop, overlay);
        }

        private static bool TerrainSupports(MiniFrame frame, GrayRaster terrain, byte[] contrast, bool[] overlay, Similarity fit)
        {
            GrayRaster fine = terrain.Reduce(Math.Max(1, terrain.Width / 1080));
            Sample[] samples = DenseSamples(frame, contrast, fine.WorldPerPixel, overlay);
            PointF center = fit.Apply(MiniFrame.Center);
            var candidate = new Candidate { X = center.X, Y = center.Y, Scale = fit.Scale, Angle = fit.Angle };
            if (samples.Length < 60 || Evaluate(fine, samples, candidate, -1) < CrossChannelFloor) return false;
            // 两个区域能判读时，需要它们都给出更强的色差信号。
            return VerifyRegions(fine, samples, candidate, CrossChannelFloor) || VerifyRegions(fine, samples, candidate, .86, 2);
        }

        private static AbsoluteMatch FindChannel(MiniFrame frame, GrayRaster reference, byte[] channel, GrayRaster luminance,
            PointF? anchor, double radius, CancellationToken stop, bool[] overlay = null)
        {
            const int fineSearchHalfWidth = 23;
            GrayRaster fine = reference.Reduce(Math.Max(1, reference.Width / 1080));
            // 只在候选网格较小时用原始精度扫描，避免在高分辨率底图上遍历大量细网格。
            bool useFineGrid = overlay != null && anchor.HasValue && radius <= fine.WorldPerPixel * fineSearchHalfWidth;
            GrayRaster coarse = useFineGrid ? fine : reference.Reduce(Math.Max(1, reference.Width / 480));
            Sample[] sparse = Samples(frame, channel, 15, 4, overlay);
            Sample[] dense = DenseSamples(frame, channel, fine.WorldPerPixel, overlay);
            if (sparse.Length < 30 || dense.Length < 60) return null;
            if (luminance != null)
            {
                Sample[] luminanceSamples = Samples(frame, frame.Gray, 8, 2, overlay);
                if (luminanceSamples.Length < 60) return null;
                return Search(frame, coarse, fine, sparse, dense, anchor, radius, FullCircle, stop, luminance, luminanceSamples, overlay != null);
            }
            AbsoluteMatch nearNorth = Search(frame, coarse, fine, sparse, dense, anchor, radius, NearNorth, stop, reference.Terrain);
            if (nearNorth != null && nearNorth.Score >= .86) return nearNorth;
            AbsoluteMatch allAngles = Search(frame, coarse, fine, sparse, dense, anchor, radius, FullCircle, stop, reference.Terrain);
            return allAngles != null && (nearNorth == null || allAngles.Score > nearNorth.Score) ? allAngles : nearNorth;
        }

        private static AbsoluteMatch Search(MiniFrame frame, GrayRaster coarse, GrayRaster fine, Sample[] sparse, Sample[] dense, PointF? anchor,
            double radius, double[] angles, CancellationToken stop, GrayRaster otherRaster, Sample[] luminanceSamples = null, bool masked = false)
        {
            List<Candidate> candidates = Scan(coarse, sparse, anchor, radius, angles, stop);
            if (candidates.Count == 0) return null;
            var refined = new List<Candidate>();
            foreach (Candidate seed in candidates)
            {
                stop.ThrowIfCancellationRequested();
                refined.Add(Refine(fine, dense, seed, coarse.WorldPerPixel, anchor, radius));
            }
            List<Candidate> ranked = refined.OrderByDescending(c => c.Score).ToList();
            Candidate best = ranked[0];
            double margin = CandidateMargin(ranked, best);
            bool terrain = luminanceSamples != null;
            double minimumMargin = terrain ? .10 : .075, regionFloor = terrain ? .60 : .54;
            if (best.Score < (terrain ? .86 : .75) || margin < minimumMargin ||
                !VerifyRegions(fine, dense, best, regionFloor)) return null;
            if (terrain && Evaluate(otherRaster, luminanceSamples, best, -1) < CrossChannelFloor) return null;

            Candidate adjusted = best;
            if (masked)
                adjusted = RefineWithLuminance(fine, dense, otherRaster, luminanceSamples, best, anchor, radius, stop);
            else if (!terrain && otherRaster != null && fine.WorldPerPixel >= 4 && best.Score >= .86 && best.Score < .90)
                adjusted = RefineGrayPosition(frame, fine, dense, otherRaster, best, anchor, radius, stop);
            if (adjusted.Score > best.Score)
            {
                double adjustedMargin = CandidateMargin(ranked, adjusted);
                if (adjustedMargin >= minimumMargin && VerifyRegions(fine, dense, adjusted, regionFloor))
                {
                    best = adjusted;
                    margin = adjustedMargin;
                }
            }
            var center = new PointF((float)best.X, (float)best.Y);
            return new AbsoluteMatch(Similarity.At(best.Scale, best.Angle, MiniFrame.Center, center), best.Score, margin);
        }

        private static Candidate RefineGrayPosition(MiniFrame frame, GrayRaster luminance, Sample[] luminanceSamples, GrayRaster terrain,
            Candidate initial, PointF? anchor, double radius, CancellationToken stop)
        {
            GrayRaster fineTerrain = terrain.Reduce(Math.Max(1, terrain.Width / 1080));
            Sample[] samples = DenseSamples(frame, Pixels.TerrainContrast(frame.Bgr), fineTerrain.WorldPerPixel, null);
            if (samples.Length < 60) return initial;
            Candidate seed = initial;
            seed.Score = Evaluate(fineTerrain, samples, seed, -1);
            Candidate adjusted = RefineWithLuminance(fineTerrain, samples, luminance, luminanceSamples, seed, anchor, radius, stop, true);
            if (adjusted.Score <= seed.Score || adjusted.Score < .86 || !VerifyRegions(fineTerrain, samples, adjusted, .60)) return initial;
            adjusted.Score = Evaluate(luminance, luminanceSamples, adjusted, -1);
            return adjusted;
        }

        private static Candidate RefineWithLuminance(GrayRaster fine, Sample[] dense, GrayRaster luminance, Sample[] luminanceSamples,
            Candidate initial, PointF? anchor, double radius, CancellationToken stop, bool checkAdjacentScales = false)
        {
            Candidate best = initial;
            double luminanceScore = Evaluate(luminance, luminanceSamples, initial, -1);
            double[] scaleRatios = checkAdjacentScales ? new[] { 1, 1 / 1.20, 1.20 } : new[] { 1.0 };
            // 每次从原候选附近出发，要求地形色差和灰度证据一起改善。
            foreach (double turn in new[] { -.14, 0, .14 })
                foreach (double ratio in scaleRatios)
                {
                    stop.ThrowIfCancellationRequested();
                    Candidate seed = initial;
                    seed.Angle += turn;
                    seed.Scale *= ratio;
                    Candidate adjusted = Refine(fine, dense, seed, fine.WorldPerPixel * 3, anchor, radius);
                    if (Distance(initial, adjusted) > fine.WorldPerPixel * 4 || adjusted.Score <= best.Score) continue;
                    double adjustedLuminance = Evaluate(luminance, luminanceSamples, adjusted, -1);
                    if (adjustedLuminance <= luminanceScore) continue;
                    best = adjusted;
                    luminanceScore = adjustedLuminance;
                }
            return best;
        }

        private static double CandidateMargin(IEnumerable<Candidate> ranked, Candidate best)
        {
            double separate = Math.Max(44, best.Scale * 18);
            return best.Score - ranked.Where(candidate => Distance(candidate, best) > separate).Select(candidate => candidate.Score).DefaultIfEmpty(.50).Max();
        }

        private static bool[] BlueOverlayMask(MiniFrame frame)
        {
            const int size = MiniFrame.Size, padding = 4, maxIconSize = 36;
            var unvisited = new bool[frame.Gray.Length];
            for (int y = 0; y < size; y++)
                for (int x = 0; x < size; x++)
                {
                    int pixel = y * size + x, index = pixel * 3;
                    int blue = frame.Bgr[index], green = frame.Bgr[index + 1], red = frame.Bgr[index + 2];
                    unvisited[pixel] = blue >= 130 && blue - red >= 34 && green - red >= 13 &&
                        MiniFrame.Inside(new PointF(x, y), 83);
                }

            bool[] mask = null;
            var component = new List<int>();
            for (int pixel = 0; pixel < unvisited.Length; pixel++)
            {
                if (!unvisited[pixel]) continue;
                component.Clear();
                component.Add(pixel);
                unvisited[pixel] = false;
                int left = size, right = 0, top = size, bottom = 0;
                for (int i = 0; i < component.Count; i++)
                {
                    int x = component[i] % size, y = component[i] / size;
                    left = Math.Min(left, x); right = Math.Max(right, x);
                    top = Math.Min(top, y); bottom = Math.Max(bottom, y);
                    // 候选均在圆形小地图内部，周围八个像素也都在缓冲区内。
                    for (int dy = -1; dy <= 1; dy++)
                        for (int dx = -1; dx <= 1; dx++)
                        {
                            int neighbor = component[i] + dy * size + dx;
                            if (!unvisited[neighbor]) continue;
                            unvisited[neighbor] = false;
                            component.Add(neighbor);
                        }
                }
                // 保留成片的青蓝水域，只去掉图标大小的色块及其浅色光晕。
                if (component.Count < 3 || right - left >= maxIconSize || bottom - top >= maxIconSize) continue;
                if (mask == null) mask = new bool[frame.Gray.Length];
                foreach (int item in component)
                {
                    int x = item % size, y = item / size;
                    for (int row = y - padding; row <= y + padding; row++)
                        for (int column = x - padding; column <= x + padding; column++)
                            mask[row * size + column] = true;
                }
            }
            return mask;
        }

        private static Sample[] DenseSamples(MiniFrame frame, byte[] channel, double worldPerPixel, bool[] overlay)
        {
            int smoothing = overlay == null ? 2 : Math.Max(1, Math.Min(4, (int)(worldPerPixel / 2.273)));
            int step = overlay == null ? 8 : Math.Max(6, 2 * smoothing);
            return Samples(frame, channel, step, smoothing, overlay);
        }

        private static Sample[] Samples(MiniFrame frame, byte[] channel, int step, int smoothing, bool[] overlay)
        {
            var samples = new List<Sample>();
            bool terrain = channel != frame.Gray;
            for (int y = 26; y <= 159; y += step)
                for (int x = 26; x <= 159; x += step)
                {
                    var at = new PointF(x, y);
                    if (!MiniFrame.Inside(at, 71) || MiniFrame.Inside(at, 17)) continue;
                    int sum = 0, bright = 0;
                    for (int dy = -smoothing; dy <= smoothing; dy++)
                        for (int dx = -smoothing; dx <= smoothing; dx++)
                        {
                            int index = (y + dy) * MiniFrame.Size + x + dx;
                            sum += channel[index];
                            if (frame.Gray[index] >= 211 || (terrain && frame.IconBrightness[index] >= 180) || (overlay != null && overlay[index])) bright++;
                        }
                    int count = (smoothing * 2 + 1) * (smoothing * 2 + 1);
                    // 高亮图标会让附近色调明显偏离底图。
                    if (bright > count * .06) continue;
                    samples.Add(new Sample { X = x - MiniFrame.Center.X, Y = y - MiniFrame.Center.Y, Gray = (double)sum / count,
                        Quadrant = (x > MiniFrame.Center.X ? 1 : 0) + (y > MiniFrame.Center.Y ? 2 : 0) });
                }
            return samples.ToArray();
        }

        private static List<Candidate> Scan(GrayRaster raster, Sample[] samples, PointF? anchor, double radius, double[] angles, CancellationToken stop)
        {
            // 每格保留最佳候选，避免同一个地点占满后续细化名额。
            const int binSize = 18;
            int columns = (raster.Width + binSize - 1) / binSize;
            var cells = new Candidate[columns * ((raster.Height + binSize - 1) / binSize)];
            double world = raster.WorldPerPixel;
            double origin = (world - 1) * .5;
            var xOffsets = new int[samples.Length];
            var yOffsets = new int[samples.Length];
            var offsets = new int[samples.Length];
            double[] gray = samples.Select(p => p.Gray).ToArray();
            double sumX = gray.Sum(), sqX = gray.Sum(g => g * g);
            int stride = anchor.HasValue ? 1 : 2;
            foreach (double scale in new[] { 1.31, 1.58, 1.90, 2.273, 2.72, 3.26, 3.91, 4.69 })
                foreach (double angle in angles)
                {
                    double a = scale / world * Math.Cos(angle), b = scale / world * Math.Sin(angle);
                    for (int i = 0; i < samples.Length; i++)
                    {
                        xOffsets[i] = (int)Math.Round(a * samples[i].X - b * samples[i].Y);
                        yOffsets[i] = (int)Math.Round(b * samples[i].X + a * samples[i].Y);
                        offsets[i] = xOffsets[i] + yOffsets[i] * raster.Width;
                    }
                    int left = -xOffsets.Min(), top = -yOffsets.Min();
                    int right = raster.Width - xOffsets.Max(), bottom = raster.Height - yOffsets.Max();
                    if (anchor.HasValue)
                    {
                        left = Math.Max(left, (int)Math.Ceiling((anchor.Value.X - radius - origin) / world));
                        top = Math.Max(top, (int)Math.Ceiling((anchor.Value.Y - radius - origin) / world));
                        right = Math.Min(right, (int)Math.Floor((anchor.Value.X + radius - origin) / world) + 1);
                        bottom = Math.Min(bottom, (int)Math.Floor((anchor.Value.Y + radius - origin) / world) + 1);
                    }
                    for (int y = top; y < bottom; y += stride)
                    {
                        stop.ThrowIfCancellationRequested();
                        for (int x = left; x < right; x += stride)
                        {
                            double worldX = x * world + origin, worldY = y * world + origin;
                            if (!InAnchor(worldX, worldY, anchor, radius)) continue;
                            int cell = (y / binSize) * columns + x / binSize;
                            int index = y * raster.Width + x, sumY = 0, sqY = 0;
                            double dot = 0;
                            for (int i = 0; i < offsets.Length; i++)
                            {
                                int value = raster.Gray[index + offsets[i]];
                                sumY += value; sqY += value * value; dot += gray[i] * value;
                            }
                            double score = Pixels.Correlation(offsets.Length, sumX, sumY, sqX, sqY, dot);
                            if (score > cells[cell].Score)
                                cells[cell] = new Candidate { X = worldX, Y = worldY, Scale = scale, Angle = angle, Score = score };
                        }
                    }
                }
            return cells.Where(c => c.Score > .28).OrderByDescending(c => c.Score).Take(18).ToList();
        }

        private static bool InAnchor(double x, double y, PointF? anchor, double radius)
        {
            if (!anchor.HasValue) return true;
            double dx = x - anchor.Value.X, dy = y - anchor.Value.Y;
            return dx * dx + dy * dy <= radius * radius;
        }

        private static Candidate Refine(GrayRaster raster, Sample[] dense, Candidate seed, double coarseStep, PointF? anchor, double radius)
        {
            Candidate best = seed;
            best.Score = Evaluate(raster, dense, best, -1);
            double step = Math.Max(raster.WorldPerPixel * .5, coarseStep * .5);
            for (int pass = 0; pass < 4; pass++, step *= .5)
            {
                Candidate center = best;
                int span = pass == 0 ? 2 : 1;
                for (int dy = -span; dy <= span; dy++)
                    for (int dx = -span; dx <= span; dx++)
                    {
                        Candidate check = center;
                        check.X += dx * step;
                        check.Y += dy * step;
                        if (InAnchor(check.X, check.Y, anchor, radius)) Check(raster, dense, check, ref best);
                    }
                center = best;
                for (int da = -1; da <= 1; da++)
                    for (int ds = -1; ds <= 1; ds++)
                    {
                        Candidate check = center;
                        check.Angle += da * .095 / (1 << pass);
                        check.Scale += ds * center.Scale * .102 / (1 << pass);
                        Check(raster, dense, check, ref best);
                    }
            }
            return best;
        }

        private static void Check(GrayRaster raster, Sample[] dense, Candidate check, ref Candidate best)
        {
            check.Score = Evaluate(raster, dense, check, -1);
            if (check.Score > best.Score) best = check;
        }

        private static bool VerifyRegions(GrayRaster raster, Sample[] dense, Candidate candidate, double threshold, int minimumRegions = 3)
        {
            int count = 0;
            for (int i = 0; i < 4; i++) if (Evaluate(raster, dense, candidate, i) > threshold) count++;
            return count >= minimumRegions;
        }

        private static double Evaluate(GrayRaster raster, Sample[] samples, Candidate candidate, int quadrant)
        {
            double unit = raster.WorldPerPixel, a = candidate.Scale / unit * Math.Cos(candidate.Angle), b = candidate.Scale / unit * Math.Sin(candidate.Angle);
            double x0 = (candidate.X + .5) / unit - .5, y0 = (candidate.Y + .5) / unit - .5;
            double sx = 0, sy = 0, qx = 0, qy = 0, dot = 0;
            int n = 0;
            foreach (Sample sample in samples)
            {
                if (quadrant >= 0 && sample.Quadrant != quadrant) continue;
                double x = x0 + a * sample.X - b * sample.Y, y = y0 + b * sample.X + a * sample.Y;
                if (x < 0 || y < 0 || x >= raster.Width - 1 || y >= raster.Height - 1) return -1;
                double value = raster.Sample(x, y);
                sx += sample.Gray; sy += value; qx += sample.Gray * sample.Gray; qy += value * value; dot += sample.Gray * value;
                n++;
            }
            return Pixels.Correlation(n, sx, sy, qx, qy, dot);
        }

        private static double Distance(Candidate a, Candidate b)
        {
            return Similarity.Distance(new PointF((float)a.X, (float)a.Y), new PointF((float)b.X, (float)b.Y));
        }
    }

    internal enum Presence { Unknown, Occluded, Present, Absent }

    internal sealed class Disappearance
    {
        private int sightings, missing;
        private long firstMissing, lastFrame;
        internal bool Seen { get; private set; }

        internal bool Observe(Presence presence, long tick)
        {
            if (lastFrame != 0 && (tick <= lastFrame || tick - lastFrame > 1000))
            {
                Seen = false;
                sightings = missing = 0;
            }
            lastFrame = tick;
            if (presence == Presence.Present)
            {
                Seen = Seen || ++sightings >= 3;
                missing = 0;
                return false;
            }
            sightings = 0;
            if (presence != Presence.Absent)
            {
                missing = 0;
                return false;
            }
            if (!Seen) return false;
            if (missing++ == 0) firstMissing = tick;
            return missing >= 5 && tick - firstMissing >= 2000;
        }
    }

    internal struct MinimapMark
    {
        internal readonly PointF Center;
        internal readonly int Size;
        internal MinimapMark(PointF center, int size) { Center = center; Size = size; }
    }

    internal sealed class MinimapGlyph
    {
        private const int LargestGlyph = 26, Padding = 2, BrightGlyph = 184;
        internal const int VisibleRadius = MiniFrame.Size / 2 - LargestGlyph / 2 - Padding;

        private struct Sample
        {
            internal readonly int Offset, Alpha;
            internal Sample(int offset, int alpha) { Offset = offset; Alpha = alpha; }
        }

        private sealed class Shape
        {
            internal readonly int[] Inside, Outside;
            internal readonly Sample[] Pixels;
            internal readonly int Size, AlphaSum, AlphaSquares;

            internal Shape(int size, List<Sample> pixels, List<int> inside, List<int> outside)
            {
                Size = size;
                Pixels = pixels.ToArray();
                Inside = inside.ToArray();
                Outside = outside.ToArray();
                AlphaSum = Pixels.Sum(p => p.Alpha);
                AlphaSquares = Pixels.Sum(p => p.Alpha * p.Alpha);
            }
        }

        private readonly Shape[] shapes;
        private readonly bool isAstraxiom;

        internal MinimapGlyph(Bitmap icon, WikiFeature feature)
        {
            isAstraxiom = feature == WikiFeature.Astraxiom;
            var variants = new List<Shape>();
            foreach (int size in new[] { 11, 14, 17, 20, 22, 24, LargestGlyph })
            {
                double scale = (double)size / Math.Max(icon.Width, icon.Height);
                int width = Math.Max(1, (int)Math.Round(icon.Width * scale));
                int height = Math.Max(1, (int)Math.Round(icon.Height * scale));
                var inside = new List<int>();
                var outside = new List<int>();
                var pixels = new List<Sample>();
                using (var scaled = new Bitmap(width + Padding * 2, height + Padding * 2))
                {
                    using (Graphics drawing = Graphics.FromImage(scaled))
                    {
                        drawing.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBilinear;
                        drawing.DrawImage(icon, new Rectangle(Padding, Padding, width, height));
                    }
                    for (int y = 0; y < scaled.Height; y++)
                        for (int x = 0; x < scaled.Width; x++)
                        {
                            int offset = (y - scaled.Height / 2) * MiniFrame.Size + x - scaled.Width / 2;
                            int alpha = scaled.GetPixel(x, y).A;
                            pixels.Add(new Sample(offset, alpha));
                            if (alpha >= 153) inside.Add(offset);
                            if (alpha <= 18) outside.Add(offset);
                        }
                }
                if (inside.Count >= 14 && outside.Count >= 14) variants.Add(new Shape(size, pixels, inside, outside));
            }
            shapes = variants.ToArray();
        }

        internal PointF? Find(MiniFrame frame, PointF expected, int radius = 8)
        {
            MinimapMark? found = Find(frame, expected, radius, IconTemplate.InnerViewRadius, IconTemplate.OuterViewRadius, true);
            return found.HasValue ? found.Value.Center : (PointF?)null;
        }

        internal MinimapMark? FindVisible(MiniFrame frame, PointF expected)
        {
            return Find(frame, expected, 8, 0, VisibleRadius, false);
        }

        private MinimapMark? Find(MiniFrame frame, PointF expected, int radius, int inner, int outer, bool forProgress)
        {
            if (!frame.Usable || !MiniFrame.Inside(expected, outer) || MiniFrame.Inside(expected, inner)) return null;
            int centerX = (int)Math.Round(expected.X), centerY = (int)Math.Round(expected.Y);
            MinimapMark? found = null;
            double best = 0;
            for (int y = centerY - radius; y <= centerY + radius; y++)
                for (int x = centerX - radius; x <= centerX + radius; x++)
                {
                    var at = new PointF(x, y);
                    double distance = Similarity.Distance(at, expected);
                    if (distance > radius || !MiniFrame.Inside(at, outer) || MiniFrame.Inside(at, inner)) continue;
                    int index = y * MiniFrame.Size + x;
                    foreach (Shape shape in shapes)
                    {
                        double score = Score(frame.IconBrightness, index, shape, forProgress) - distance * .006;
                        if (score <= best) continue;
                        best = score;
                        found = new MinimapMark(at, shape.Size);
                    }
                }
            return found;
        }

        private double Score(byte[] brightness, int index, Shape shape, bool forProgress)
        {
            int sumInside = 0, sumOutside = 0;
            foreach (int offset in shape.Inside) sumInside += brightness[index + offset];
            if (sumInside < shape.Inside.Length * (forProgress ? BrightGlyph : 135)) return 0;
            foreach (int offset in shape.Outside) sumOutside += brightness[index + offset];
            double contrast = (double)sumInside / shape.Inside.Length - (double)sumOutside / shape.Outside.Length;
            if (contrast < 33) return 0;

            // 游戏会混合图案和底图颜色，按轮廓的明暗变化识别半透明白色图标。
            int sum = 0, squares = 0, dot = 0;
            foreach (Sample sample in shape.Pixels)
            {
                int white = brightness[index + sample.Offset];
                sum += white;
                squares += white * white;
                dot += white * sample.Alpha;
            }
            double match = Pixels.Correlation(shape.Pixels.Length, shape.AlphaSum, sum, shape.AlphaSquares, squares, dot);
            // 较暗的星律轮廓需要更清晰，避免把遗迹的浅色纹理当作图标。
            double outlineThreshold = forProgress ? .68 : .59;
            if (!forProgress && isAstraxiom && sumInside < shape.Inside.Length * BrightGlyph) outlineThreshold = .66;
            return match >= outlineThreshold ? match : 0;
        }

    }

    internal static class ChallengeCompletion
    {
        internal static bool HasCheck(MiniFrame frame, MinimapMark mark)
        {
            if (mark.Size < 18 || !IconTemplate.InView(mark.Center)) return false;
            // 绿勾在挑战图案右下角，短臂向右下，长臂向右上。
            int centerX = (int)Math.Round(mark.Center.X + mark.Size * .28);
            int centerY = (int)Math.Round(mark.Center.Y + mark.Size * .38);
            byte[] color = frame.Bgr;
            for (int y = centerY - 2; y <= centerY + 2; y++)
                for (int x = centerX - 2; x <= centerX + 2; x++)
                {
                    int first = Stroke(color, x - 1, y - 1), elbow = Stroke(color, x, y);
                    int middle = Stroke(color, x + 1, y - 1), last = Stroke(color, x + 2, y - 2);
                    if (first == 0 || elbow == 0 || middle == 0 || last == 0) continue;
                    int gap = Green(color, x, y - 2);
                    if (Math.Min(first, last) - gap < 24) continue;
                    int surrounding = gap + Green(color, x + 1, y - 2) +
                        Green(color, x, y + 2) + Green(color, x + 1, y + 2) + Green(color, x + 2, y + 1) +
                        Green(color, x + 3, y) + Green(color, x + 4, y - 1) + Green(color, x - 1, y + 1);
                    if (2 * (first + elbow + middle + last) - surrounding >= 8 * 30) return true;
                }
            return false;
        }

        private static int Stroke(byte[] color, int x, int y)
        {
            int offset = (y * MiniFrame.Size + x) * 3;
            int blue = color[offset], green = color[offset + 1], red = color[offset + 2];
            int greenLead = green - Math.Max(red, blue);
            if (green < 128 || greenLead < 20) return 0;
            // 偏青的完成勾仍以绿色为主，且笔画像素有更明显的亮度与色差。
            bool blueTinted = green >= 160 && greenLead >= 35 && blue >= red && blue - red <= greenLead;
            return Math.Abs(red - blue) <= 14 || blueTinted ? green : 0;
        }

        private static int Green(byte[] color, int x, int y)
        {
            return color[(y * MiniFrame.Size + x) * 3 + 1];
        }
    }

    internal static class IconTemplate
    {
        private const int Radius = 6;
        private const int Side = 2 * Radius + 1;
        internal const int ByteCount = Side * Side * 3;
        internal const int InnerViewRadius = 28, OuterViewRadius = 63;
        private static readonly Point[] Circle = (from dy in Enumerable.Range(-Radius, Side)
            from dx in Enumerable.Range(-Radius, Side) where dx * dx + dy * dy <= Radius * Radius select new Point(dx, dy)).ToArray();

        internal static bool InView(PointF point)
        {
            return MiniFrame.Inside(point, OuterViewRadius) && !MiniFrame.Inside(point, InnerViewRadius);
        }

        internal static byte[] Register(MiniFrame frame, PointF point)
        {
            if (!frame.Usable || !InView(point)) return null;
            int x = (int)Math.Round(point.X), y = (int)Math.Round(point.Y), index = 0;
            var snapshot = new byte[ByteCount];
            for (int row = y - Radius; row <= y + Radius; row++)
            {
                int length = Side * 3;
                Array.Copy(frame.Bgr, (row * MiniFrame.Size + x - Radius) * 3, snapshot, index, length);
                index += length;
            }
            double sum = 0, squares = 0;
            foreach (Point offset in Circle)
            {
                double luma = Luma(snapshot, TemplateIndex(offset));
                sum += luma;
                squares += luma * luma;
            }
            double variance = (squares - sum * sum / Circle.Length) / Circle.Length;
            return variance >= 100 ? snapshot : null;
        }

        internal static Presence Observe(MiniFrame frame, PointF expected, byte[] snapshot, double angleChange)
        {
            if (!frame.Usable || !InView(expected) || Math.Abs(Math.IEEERemainder(angleChange, 2 * Math.PI)) > .16)
                return Presence.Unknown;
            int x = (int)Math.Round(expected.X), y = (int)Math.Round(expected.Y);
            double best = Compare(frame.Bgr, snapshot, x, y);
            if (best >= .83) return Presence.Present;
            for (int dy = -5; dy <= 5; dy++)
                for (int dx = -5; dx <= 5; dx++)
                {
                    if (dx == 0 && dy == 0) continue;
                    double score = Compare(frame.Bgr, snapshot, x + dx, y + dy);
                    if (score >= .83) return Presence.Present;
                    best = Math.Max(best, score);
                }
            return best < .59 ? Presence.Absent : Presence.Unknown;
        }

        private static double Compare(byte[] frame, byte[] template, int x, int y)
        {
            double sa = 0, sb = 0, aa = 0, bb = 0, dot = 0, color = 0;
            foreach (Point offset in Circle)
            {
                int f = ((y + offset.Y) * MiniFrame.Size + x + offset.X) * 3, t = TemplateIndex(offset);
                double a = Luma(frame, f), b = Luma(template, t);
                sa += a; sb += b; aa += a * a; bb += b * b; dot += a * b;
                color += Math.Abs(frame[f] - template[t]) + Math.Abs(frame[f + 1] - template[t + 1]) + Math.Abs(frame[f + 2] - template[t + 2]);
            }
            double correlation = Pixels.Correlation(Circle.Length, sa, sb, aa, bb, dot);
            return .74 * correlation + .26 * (1 - color / (Circle.Length * 3 * 175));
        }

        private static int TemplateIndex(Point offset) { return ((offset.Y + Radius) * Side + offset.X + Radius) * 3; }
        private static double Luma(byte[] bytes, int i) { return (29 * bytes[i] + 150 * bytes[i + 1] + 77 * bytes[i + 2]) / 256.0; }
    }
}
