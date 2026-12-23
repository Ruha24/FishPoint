using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Садок не показывает удилище и леску. Это подсказки для подтверждения
    // пользователем, а не новые поимки для CSV или весовых заданий.
    internal static class Keepnet
    {
        static readonly Regex title=new Regex(@"^садок(?:\s*\(?\d+\s*/\s*\d+\)?)?$",RegexOptions.IgnoreCase);
        static readonly Regex weight=new Regex(@"^(?:масса\s*:?\s*)?\d{1,3}\s*г\.?$",RegexOptions.IgnoreCase);

        static bool Aligned(Row name,Row mass) {
            double h=Math.Max(1,Math.Max(name.H,mass.H));
            double dy=Math.Abs(mass.Y-name.Y);
            return dy>0.45*h && dy<=3.5*h &&
                (Math.Abs(name.X-mass.X)<1.6*h ||
                 Math.Abs(name.X+name.W/2-mass.X-mass.W/2)<1.6*h);
        }

        // Масса на карточке набрана почти вдвое мельче названия. Уточняем
        // только её на фрагментах того же кадра без повторного захвата.
        static IEnumerable<Row> SmallText(Bitmap frame,Reader reader) {
            int nx=Math.Min(4,(frame.Width+999)/1000), ny=Math.Min(3,(frame.Height+1099)/1100);
            for(int i=0;i<nx;i++) for(int j=0;j<ny;j++) {
                var area=Rectangle.FromLTRB(i*frame.Width/nx,j*frame.Height/ny,
                    (i+1)*frame.Width/nx,(j+1)*frame.Height/ny);
                var tile=Rectangle.Intersect(new Rectangle(Point.Empty,frame.Size),
                    Rectangle.Inflate(area,100,36));
                using(var part=frame.Clone(tile,frame.PixelFormat)) {
                    foreach(var line in reader.ReadRows(part)) {
                        line.X+=tile.X;
                        line.Y+=tile.Y;
                        if(area.Contains((int)line.X,(int)line.Y) && weight.IsMatch(line.Text.Trim()))
                            yield return line;
                    }
                }
            }
        }

        internal static string Read(List<Row> rows,Bitmap frame=null,Reader reader=null) {
            var header=rows.FirstOrDefault(r=>title.IsMatch(r.Text.Trim()));
            if(header==null) return null;
            var below=rows.Where(r=>r.Y>header.Y+header.H).ToList();
            var names=below.Where(r=>Reader.ExactName(r.Text)!="").ToList();
            foreach(var first in below.Where(r=>!names.Contains(r) && r.Text.Length<36)) {
                var second=below.FirstOrDefault(r=>r.Y>first.Y+0.6*first.H &&
                    r.Y<first.Y+2*first.H && Math.Abs(r.X-first.X)<first.H);
                if(second==null || Reader.ExactName(first.Text+" "+second.Text)=="") continue;
                names.Add(new Row(first.Text+" "+second.Text,first.X,first.Y,first.W,first.H));
            }
            var masses=below.Where(r=>weight.IsMatch(r.Text.Trim())).ToList();
            if(names.Count>0 && frame!=null && frame.Width>1200 && reader!=null) {
                foreach(var mass in SmallText(frame,reader)) {
                    if(!masses.Any(r=>Math.Abs(r.X-mass.X)<mass.H && Math.Abs(r.Y-mass.Y)<mass.H))
                        masses.Add(mass);
                }
            }
            var found=new SortedDictionary<string,int>(StringComparer.Ordinal);
            foreach(var name in names) {
                var hits=masses.Where(r=>Aligned(name,r)).Take(2).ToArray();
                if(hits.Length!=1 || names.Count(r=>Aligned(r,hits[0]))!=1) continue;
                int grams=Reader.ParseGrams(hits[0].Text);
                if(grams<1 || grams>100) continue;
                string fish=Reader.ExactName(name.Text);
                int old;
                if(!found.TryGetValue(fish,out old) || grams<old) found[fish]=grams;
            }
            if(found.Count==0 || found.Count>100) return null;
            return "keepnet\t"+string.Join("\t",found.Select(pair=>pair.Key+"|"+pair.Value));
        }
    }
}
