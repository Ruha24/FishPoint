using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Store only non-personal scene characteristics, never lines from Player.log.
    internal sealed class WaterSignature
    {
        public readonly string Shape;
        public readonly int Objects;
        public readonly bool Vyunok;
        public WaterSignature(string shape,int objects,bool vyunok=false) {
            Shape=shape;
            Objects=objects;
            Vyunok=vyunok;
        }
        public bool Similar(WaterSignature sample) {
            int tolerance=Math.Max(500,Math.Min(2500,sample.Objects/70));
            return Shape==sample.Shape && Math.Abs(Objects-sample.Objects)<=tolerance;
        }
    }

    internal sealed class WaterMemory
    {
        sealed class Sample {
            public string Slug;
            public WaterSignature Scene;
            public string Line { get { return Slug+"\t"+Scene.Shape+"\t"+Scene.Objects; } }
        }
        readonly string file;
        List<Sample> samples=new List<Sample>();
        public string Error { get; private set; }
        public string Slugs { get { return string.Join(",",samples.Select(s=>s.Slug).Distinct().OrderBy(s=>s)); } }
        public WaterMemory(string folder) {
            Error="";
            if(string.IsNullOrEmpty(folder)) return;
            file=Path.Combine(folder,"waters-v1.tsv");
            try { samples=Read(); }
            catch(IOException) { Error="Не удалось прочитать waters-v1.tsv. Обучение приостановлено."; }
            catch(UnauthorizedAccessException) { Error="Нет доступа к waters-v1.tsv."; }
        }
        List<Sample> Read() {
            var result=new List<Sample>();
            if(!File.Exists(file)) return result;
            foreach(var line in File.ReadLines(file,Encoding.UTF8)) {
                var fields=line.Split('\t');
                int count;
                if(fields.Length!=3 || WaterTracker.Name(fields[0])=="" ||
                   !Regex.IsMatch(fields[1],@"^[1-9]\d{0,4}:[01]:\d{1,3}:\d{1,3}:[01]$") ||
                   !int.TryParse(fields[2],out count) || count<10000 || count>10000000)
                    throw new IOException("Unrecognized water profile");
                result.Add(new Sample{Slug=fields[0], Scene=new WaterSignature(fields[1],count)});
            }
            return result;
        }
        public string Identify(WaterSignature scene,out bool ambiguous) {
            ambiguous=false;
            if(scene==null) return "";
            string answer=scene.Vyunok ? "vyunok" : "";
            foreach(var sample in samples) {
                if(!scene.Similar(sample.Scene)) continue;
                if(answer!="" && answer!=sample.Slug) {
                    ambiguous=true;
                    return "";
                }
                answer=sample.Slug;
            }
            return answer;
        }
        // A correction during the same visit replaces just the newly added example.
        // Labels from independent visits coexist so ambiguous matches stay unknown.
        public string Update(string slug, WaterSignature scene, string replace) {
            if(Error!="" || file==null || WaterTracker.Name(slug)=="") throw new IOException();
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            using(var guard=new FileStream(file+".lock",FileMode.OpenOrCreate,FileAccess.Write,FileShare.None)) {
                var next=Read();
                string added="";
                if(scene==null) next.RemoveAll(s=>s.Slug==slug);
                else {
                    if(replace!="") next.RemoveAll(s=>s.Line==replace);
                    var item=new Sample{Slug=slug,Scene=scene};
                    if(!next.Any(s=>s.Line==item.Line)) {
                        next.Add(item);
                        added=item.Line;
                    }
                }
                string temp=file+"."+Guid.NewGuid().ToString("N")+".tmp";
                try {
                    File.WriteAllLines(temp,next.Select(s=>s.Line),new UTF8Encoding(false));
                    if(File.Exists(file)) File.Replace(temp,file,null);
                    else File.Move(temp,file);
                    samples=next;
                    return added;
                } finally { if(File.Exists(temp)) File.Delete(temp); }
            }
        }
    }
}
