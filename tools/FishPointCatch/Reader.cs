using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using Windows.Graphics.Imaging;
using Windows.Media.Ocr;
using Windows.Globalization;

namespace FishPointCatch
{
    internal sealed class Result
    {
        public string Name;
        public int Grams;
        public bool Approximate;
        public string LengthCm="", Bait="";
        public string Key { get { return Name + "|" + Grams; } }
        public string Caption { get { return Name + "   ·   " + Grams.ToString("N0", CultureInfo.GetCultureInfo("ru-RU")) + " г"; } }
    }

    internal sealed class Row
    {
        public string Text;
        public double X, Y, W, H;
        public Row(string text, double x, double y, double w, double h)
        { Text = text; X = x; Y = y; W = w; H = h; }
    }

    internal sealed class Reader
    {
        readonly OcrEngine engine;
        // Один очищенный буфер на движок, без очереди кадров в большой куче.
        byte[] spare;
        public void ReleaseBuffer() { Interlocked.Exchange(ref spare,null); }
        static readonly Dictionary<string,string> fish = Catalog();
        static readonly Regex Weight = new Regex(
            @"(?<![\d.,\p{L}])(?<n>\d{1,4}(?:[ \u00a0]\d{3})?(?:\s*[,.]\s*\d{1,3})?)\s*(?<u>[кk]\s*[гrg]|гр?|g|r)\.?(?!\p{L})",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        public Reader()
        {
            engine = OcrEngine.TryCreateFromLanguage(new Language("ru"));
            if (engine == null) throw new InvalidOperationException("В Windows не установлено распознавание текста для русского языка.");
        }

        static string Normal(string text)
        {
            const string latin = "abcehkmoptxy";
            const string russian = "авсенкмортху";
            var b = new StringBuilder();
            foreach (char ch in text.ToLowerInvariant().Replace('ё','е')) {
                int i = latin.IndexOf(ch);
                if (i >= 0) b.Append(russian[i]);
                else if (ch >= 'а' && ch <= 'я') b.Append(ch);
            }
            return b.ToString();
        }

        static Dictionary<string,string> Catalog()
        {
            var names = new Dictionary<string,string>();
            using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("fish.json"))
            using (var r = new StreamReader(stream, Encoding.UTF8)) {
                foreach (Match m in Regex.Matches(r.ReadToEnd(), "\"([^\"\\r\\n]+)\"\\s*:")) {
                    string value = m.Groups[1].Value, key = Normal(value);
                    if (key.Length < 2) continue;
                    if (names.ContainsKey(key) && (value == value.ToUpperInvariant() || names[key].Contains("ё"))) continue;
                    names[key] = value == value.ToUpperInvariant() ? value[0] + value.Substring(1).ToLowerInvariant() : value;
                }
            }
            return names;
        }

        internal static int ParseGrams(string text)
        {
            MatchCollection hits = Weight.Matches(text);
            if (hits.Count != 1) return 0;
            Match hit = hits[0];
            string s = Regex.Replace(hit.Groups["n"].Value, @"\s", "").Replace(',','.');
            bool kg = Regex.IsMatch(hit.Groups["u"].Value, "[кk]", RegexOptions.IgnoreCase);
            decimal value;
            if (!decimal.TryParse(s, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out value)) return 0;
            if (kg) value *= 1000;
            if (value < 1 || value > 5000000 || value != decimal.Truncate(value)) return 0;
            return (int)value;
        }

        static bool OneEdit(string a, string b)
        {
            if (Math.Abs(a.Length-b.Length) > 1) return false;
            if (a.Length > b.Length) return OneEdit(b,a);
            int i = 0, j = 0, diff = 0;
            while (i < a.Length && j < b.Length) {
                if (a[i] == b[j]) { i++; j++; }
                else {
                    if (++diff > 1) return false;
                    if (a.Length == b.Length) i++;
                    j++;
                }
            }
            return diff + b.Length - j <= 1;
        }

        internal static string ExactName(string text) {
            string exact;
            return fish.TryGetValue(Normal(text),out exact) ? exact : "";
        }

        static string Identify(string text, out bool approximate)
        {
            approximate = false;
            string clean = Weight.Replace(text, " ");
            clean = Regex.Replace(clean, @"\b(вес|масса|длина|выловлен[ао]?|пойман[ао]?|улов|трофей|особь|см|мм|рыба)\b", "", RegexOptions.IgnoreCase);
            string key = Normal(clean), exact;
            if (fish.TryGetValue(key,out exact)) return exact;
            if (key.Length < 5 || key.Length > 50) return null;
            string choice = null;
            foreach (var f in fish) {
                if (!OneEdit(f.Key,key)) continue;
                if (choice != null) return null;
                choice = f.Value;
            }
            approximate = choice != null;
            return choice;
        }

        // Match a whole species label with nearby mass. Never pick an arbitrary card from a keepnet.
        internal static Result Parse(List<Row> rows)
        {
            if(PassCard.Visible(rows)) return null;
            var names = new Dictionary<Row,Tuple<string,bool>>();
            var weights = new Dictionary<Row,int>();
            foreach (var row in rows) {
                int grams = ParseGrams(row.Text);
                if (grams > 0) weights[row] = grams;
                bool approx;
                string species = Identify(row.Text,out approx);
                if (species != null) names[row] = Tuple.Create(species,approx);
            }
            if (weights.Count == 0) return null;
            foreach (var first in rows) {
                if (first.Text.Length > 45 || weights.ContainsKey(first)) continue;
                foreach (var next in rows) {
                    if (next == first || weights.ContainsKey(next) || next.Text.Length > 45) continue;
                    double h = Math.Max(first.H,next.H);
                    if (next.Y < first.Y - 0.45*h || next.Y > first.Y + 1.9*h) continue;
                    bool same = Math.Abs(first.Y-next.Y)<0.6*h;
                    if (same ? Math.Abs(first.X+first.W-next.X)>h : Math.Abs(first.X-next.X)>2*h) continue;
                    string longer;
                    if (fish.TryGetValue(Normal(first.Text+next.Text),out longer)) {
                        names[first] = Tuple.Create(longer,false);
                        names.Remove(next);
                    }
                }
            }
            Result best = null;
            double top = -1;
            var pairs = new HashSet<string>();
            foreach (var entry in names) {
                var a = entry.Key;
                foreach (var mass in weights) {
                    var b = mass.Key;
                    double h = Math.Max(10, Math.Max(a.H,b.H));
                    double dx = Math.Max(0, Math.Max(a.X,b.X) - Math.Min(a.X+a.W,b.X+b.W));
                    double dy = Math.Abs(a.Y + a.H/2 - b.Y - b.H/2);
                    if (dx > 14*h || dy > 9*h) continue;
                    var candidate = new Result { Name=entry.Value.Item1, Grams=mass.Value, Approximate=entry.Value.Item2 };
                    double score = (a.H+b.H) / (1 + (dx+dy)/h*0.15) * (candidate.Approximate ? 0.7 : 1);
                    pairs.Add(candidate.Key);
                    if (score > top) { top=score; best=candidate; }
                }
            }
            if (pairs.Count > 1 || best==null) return null;
            best.Bait=GearReader.CardBait(rows);
            var lengths=rows.SelectMany(r=>Regex.Matches(r.Text,
                @"^\s*(?:Длина\s*[:–-]?\s*)?(\d{1,3}(?:[.,]\d{1,2})?)\s*[сc][мm]\s*$",
                RegexOptions.IgnoreCase).Cast<Match>()).Select(m=>m.Groups[1].Value.Replace('.',',')).Distinct().ToList();
            if(lengths.Count==1) best.LengthCm=lengths[0];
            return best;
        }

        public Result Recognize(Bitmap frame, bool contrast, bool compact = false)
        {
            return Parse(ReadRows(frame,contrast,compact));
        }

        public List<Row> ReadRows(Bitmap frame, bool contrast=false, bool compact=false)
        {
            int limit = Math.Min(compact ? 1760 : contrast ? 2500 : 2100, (int)OcrEngine.MaxImageDimension);
            double scale = Math.Min(compact ? 1.8 : contrast ? 3.2 : 2.2, limit/(double)Math.Max(frame.Width,frame.Height));
            int w = Math.Max(1,(int)(frame.Width*scale)), h = Math.Max(1,(int)(frame.Height*scale));
            using (var bitmap=CopyFrame(frame,w,h,contrast)) {
                var result = engine.RecognizeAsync(bitmap).AsTask().GetAwaiter().GetResult();
                var rows = new List<Row>();
                foreach (var line in result.Lines) {
                    if (line.Words.Count==0) continue;
                    var words = line.Words.Select(x=>x.BoundingRect).ToArray();
                    double x0=words.Min(x=>x.X), y0=words.Min(x=>x.Y);
                    // Report coordinates in original frame pixels for hit testing.
                    rows.Add(new Row(line.Text,x0*frame.Width/w,y0*frame.Height/h,
                        (words.Max(x=>x.Right)-x0)*frame.Width/w,(words.Max(x=>x.Bottom)-y0)*frame.Height/h));
                }
                return rows;
            }
        }

        SoftwareBitmap CopyFrame(Bitmap frame,int w,int h,bool contrast) {
            int length=checked(w*h*4);
            byte[] pixels=Interlocked.Exchange(ref spare,null);
            if(pixels==null || pixels.Length<length) pixels=new byte[length];
            try {
                Scale(frame,w,h,pixels);
                if (contrast) {
                    for (int i=0; i<length; i+=4) {
                        byte light=(byte)Math.Max(0,Math.Min(255,(218-(pixels[i]+2*pixels[i+1]+pixels[i+2])/4)*4));
                        pixels[i]=pixels[i+1]=pixels[i+2]=light;
                        pixels[i+3]=255;
                    }
                }
                return SoftwareBitmap.CreateCopyFromBuffer(pixels.AsBuffer(0,length),BitmapPixelFormat.Bgra8,w,h,BitmapAlphaMode.Ignore);
            } finally {
                Array.Clear(pixels,0,length);
                Interlocked.CompareExchange(ref spare,pixels,null);
            }
        }

        static void Scale(Bitmap frame,int w,int h,byte[] pixels) {
            using (var image = new Bitmap(w,h,PixelFormat.Format32bppArgb)) {
                using (var g = Graphics.FromImage(image)) {
                    g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    g.DrawImage(frame,new Rectangle(0,0,w,h));
                }
                var bits = image.LockBits(new Rectangle(0,0,w,h),ImageLockMode.ReadOnly,PixelFormat.Format32bppArgb);
                try { Marshal.Copy(bits.Scan0,pixels,0,w*h*4); }
                finally { image.UnlockBits(bits); }
            }
        }
    }
}
