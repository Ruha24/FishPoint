using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Передаём только проверенный номер, счётчик и поля из каталога.
    // Карточка задания не является сигналом поимки или смены водоёма.
    internal sealed class PassCard
    {
        static readonly Regex title=new Regex(
            @"^[MМ]{2}[XХ]{2}(?:V[I1l|І]{2}|Ш:?|И)\s*[/|]?\s*(?:([ЭВ]КСТРА|ОБЫЧНЫЕ|ОБЫЧНЫЙ)\s*[/|]?\s*)?Задание\s*№?\s*([0-9ЗбОO](?:\s*[0-9ЗбОO])?)\b",
            RegexOptions.IgnoreCase);
        // Windows OCR часто разделяет соседние единицы в «11 из 12».
        const string steps=@"([0-9ЗбОO](?:\s*[0-9ЗбОO]){0,2})";
        static readonly Regex state=new Regex(@"^Выполнено\s+"+steps+@"\s*(?:из|/)\s*"+steps+@"(?:\s+шаг\p{L}*)?$",RegexOptions.IgnoreCase);
        internal static int Number(string value) {
            string digits=Regex.Replace(value,@"\s","").ToUpperInvariant().Replace('З','3').Replace('Б','6').Replace('О','0').Replace('O','0');
            int n;
            return int.TryParse(digits,out n)?n:0;
        }
        static readonly Regex weightState=new Regex(@"^Выполнено\s+([\d.,]+\s*(?:кг|г))\s*(?:из|/)\s*([\d.,]+\s*(?:кг|г))$",RegexOptions.IgnoreCase);
        static readonly Regex caughtWeight=new Regex(@"^Поймано рыбы общей массой\s+([\d.,ОOЗ]+\s*(?:кг|г))$",RegexOptions.IgnoreCase);
        static readonly Regex zeroWeight=new Regex(@"^Поймано рыбы общей массой\s+[0ОO]+\s*г$",RegexOptions.IgnoreCase);
        internal static bool EmptyWeight(List<Row> rows) {
            return rows.Any(r=>zeroWeight.IsMatch(r.Text.Trim()));
        }
        static readonly Regex mass=new Regex(@"^Масса\s*[:.]?\s*([0-9ЗзОоO]+(?:[.,][0-9ЗзОоO]+)?\s*(?:кг|г))\b",RegexOptions.IgnoreCase);
        static readonly Regex lake=new Regex(@"Водо[её]м\s*:\s*(.+?)(?=\s+(?:Оснастка|Наживка|Приманка)\s*:|$)",RegexOptions.IgnoreCase);
        static readonly Regex rig=new Regex(@"Оснастка\s*:\s*(.+?)(?=\s+(?:Наживка|Приманка)\s*:|$)",RegexOptions.IgnoreCase);
        static readonly Regex bait=new Regex(@"(?:Наживка|Приманка)\s*:\s*(.+)$",RegexOptions.IgnoreCase);
        static readonly Regex length=new Regex(@"Длина\s*:\s*(\d{1,3}(?:[.,]\d)?)\s*см",RegexOptions.IgnoreCase);

        internal static bool Visible(List<Row> rows) {
            return rows.Any(r=>title.IsMatch(r.Text.Trim())) || LargeTitle(rows)!=null;
        }
        internal static bool Expected(List<Row> rows,int branch,int number) {
            // Сезон уже подтверждён на предыдущем экране. После обрезки
            // мелкий римский номер иногда полностью пропадает из OCR.
            foreach(var r in rows.Where(l=>l.Y<45 && l.X<220)) {
                var name=r.Text.Trim();
                if(name.StartsWith("ЭКСТРА ") || name.StartsWith("Задание "))
                    name="MMXXVII "+name;
                var match=title.Match(name);
                if(!match.Success) continue;
                if((branch==1)!=match.Groups[1].Value.EndsWith("КСТРА",StringComparison.OrdinalIgnoreCase)
                   || Number(match.Groups[2].Value)!=number) return false;
                r.Text=name;
                return true;
            }
            return false;
        }
        static Row LargeTitle(List<Row> rows) {
            // После уменьшения 4K-кадра остаётся читаемой крупная строка цели.
            // Это только ориентир для вырезки. Номер и ветка всё равно обязательны.
            return rows.FirstOrDefault(r=>r.Text.StartsWith("Поймать ",StringComparison.OrdinalIgnoreCase)
                && r.Text.Length>=16 && r.H>=12);
        }

        static string Parse(List<Row> rows) {
            var headers=rows.Where(r=>title.IsMatch(r.Text.Trim())).ToList();
            if(headers.Count!=1) return null;
            var top=headers[0];
            var header=title.Match(top.Text.Trim());
            string branch=header.Groups[1].Value.EndsWith("КСТРА",StringComparison.OrdinalIgnoreCase) ? "extra" : "base";
            int number=Number(header.Groups[2].Value);
            if(number<1 || number>(branch=="extra"?42:29)) return null;
            var labels=rows.Where(r=>r.Y>top.Y && r.Text.Trim().Equals("Состояние",StringComparison.OrdinalIgnoreCase)).ToList();
            if(labels.Count!=1) return null;
            var label=labels[0];
            int count=0,goal=0;
            string unit="steps";
            foreach(var r in rows.Where(r=>r.Y>label.Y && r.Y-label.Y<3*label.H && Math.Abs(r.X-label.X)<3*label.H)) {
                string text=r.Text.Trim();
                var m=state.Match(text);
                var w=weightState.Match(text);
                var weight=caughtWeight.Match(text);
                if(m.Success) {
                    count=Number(m.Groups[1].Value);
                    goal=Number(m.Groups[2].Value);
                } else if(w.Success) {
                    count=Reader.ParseGrams(w.Groups[1].Value);
                    goal=Reader.ParseGrams(w.Groups[2].Value);
                    unit="grams";
                } else if(weight.Success) {
                    if(branch=="base" && number==17) goal=30000;
                    else if(branch=="extra" && number==25) goal=50000;
                    else if(branch=="extra" && number==27) goal=1000;
                    else if(branch=="extra" && number==31) goal=3000;
                    else return null;
                    count=Reader.ParseGrams(weight.Groups[1].Value.ToUpperInvariant().Replace('О','0').Replace('O','0').Replace('З','3'));
                    unit="grams";
                } else if(text.Equals("Выполнено",StringComparison.OrdinalIgnoreCase) ||
                          text.Equals("Задание выполнено",StringComparison.OrdinalIgnoreCase)) {
                    count=goal=1;
                    unit="done";
                } else continue;
                break;
            }
            if(count<=0 || count>goal) return null;
            var fields=new List<string>{"pass",branch,number.ToString(),unit,count.ToString(),goal.ToString()};
            fields.AddRange(FishRows(rows,label.Y+label.H));
            if(fields.Count>70) return null;
            return string.Join("\t",fields);
        }

        // Нижняя страница может начинаться сразу с улова. Вызывается
        // только для карточки с уже проверенными веткой и номером.
        internal static IEnumerable<string> FishRows(List<Row> rows,double start,List<double> positions=null) {
            foreach(var line in rows.Where(r=>r.Y>start).OrderBy(r=>r.Y)) {
                var m=mass.Match(line.Text.Trim());
                if(!m.Success) continue;
                int grams=Reader.ParseGrams(m.Groups[1].Value.ToUpperInvariant().Replace('З','3').Replace('О','0').Replace('O','0'));
                if(grams==0) continue;
                var names=rows.Where(r=>r.Y<line.Y && line.Y-r.Y<=2.4*Math.Max(line.H,r.H) &&
                    Math.Abs(r.X-line.X)<1.8*Math.Max(line.H,r.H))
                    .Select(r=>Reader.ExactName(Regex.Replace(r.Text,@"^\s*#\s*\d+\s*","")))
                    .Where(s=>s!="").Distinct().ToList();
                if(names.Count!=1) continue;
                var place=lake.Match(line.Text);
                var slug=place.Success ? WaterTracker.Named(place.Groups[1].Value) : "";
                var setup=GearReader.RigName(rig.Match(line.Text).Groups[1].Value);
                var lure=GearReader.BaitName(bait.Match(line.Text).Groups[1].Value);
                var cm=length.Match(line.Text).Groups[1].Value;
                if(positions!=null) positions.Add(line.Y);
                yield return string.Join("|",names[0],grams.ToString(),slug,setup,lure,cm);
            }
        }

        internal static string Read(List<Row> rows,Bitmap frame=null,Reader reader=null) {
            var header=rows.FirstOrDefault(r=>title.IsMatch(r.Text.Trim()));
            bool large=header==null;
            if(large) header=LargeTitle(rows);
            if(header==null) return null;
            // Заголовок привязан к левому краю карточки. На широком экране
            // используем исходное разрешение её области, без второго захвата.
            if(frame!=null && reader!=null && frame.Width>1450 && header.H>=8) {
                double h=large ? header.H*0.68 : header.H;
                var rect=Rectangle.Intersect(new Rectangle(Point.Empty,frame.Size),
                    Rectangle.Ceiling(new RectangleF((float)(header.X-3*h),(float)(header.Y-(large?3.5:1.6)*h),
                        (float)(80*h),(float)(80*h))));
                if(rect.Width>=400 && rect.Height>=160 && rect.Width<frame.Width) {
                    using(var region=frame.Clone(rect,frame.PixelFormat)) {
                        var message=Parse(reader.ReadRows(region));
                        if(message!=null) return message;
                    }
                }
            }
            return Parse(rows);
        }

        string previous, sent;
        DateTime last;
        internal string Confirm(string message,DateTime now) {
            if(message==null || now-last>TimeSpan.FromSeconds(5)) previous=null;
            last=now;
            bool verified=message!=null && previous==message;
            previous=message;
            if(message==null) sent=null;
            if(!verified || sent==message) return null;
            sent=message;
            return message;
        }
    }
}
