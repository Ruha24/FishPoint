using System;
using System.Text.RegularExpressions;

namespace FishPointCatch
{
    // Both confirmed visits in the 23 Dec log have the same warnings and file
    // count. Object totals vary. Do not classify by a count on its own.
    internal sealed class WaterLog
    {
        static readonly Regex files = new Regex(
            @"^Unloading (\d+) Unused Serialized files \(Serialized files now loaded: 0\)$");
        static readonly Regex objects = new Regex(
            @"^Unloading \d+ unused Assets to reduce memory usage\. Loaded Objects now: (\d+)\.$");
        int linesLeft, colliders, lod, boxes;
        bool birds, benchmark, vyunok;
        string pending;
        public WaterSignature Current { get; private set; }
        public void Clear() {
            linesLeft=colliders=lod=boxes=0;
            birds=benchmark=vyunok=false;
            pending=null;
            Current=null;
        }

        // A serialized-files line invalidates the last scene immediately.
        // Only a complete pair followed by a plausible world size is teachable.
        public bool Feed(string line) {
            if(line.StartsWith("Product name: RussianFishing4",StringComparison.Ordinal)
                || line.Contains("Game server disconnected:") || line=="Shutdown TerminateApp") {
                Clear();
                return true;
            }
            if(pending!=null) {
                string shape=pending;
                pending=null;
                var totals=objects.Match(line);
                int count;
                if(totals.Success && int.TryParse(totals.Groups[1].Value,out count)
                    && count>=10000 && count<=10000000) {
                    Current=new WaterSignature(shape,count,vyunok && count>=72500 && count<=73500);
                    return true;
                }
            }
            if(line.StartsWith("Unloading ",StringComparison.Ordinal)) {
                var m=files.Match(line);
                if(m.Success) {
                    string n=m.Groups[1].Value;
                    bool match=n=="8" && linesLeft>0 && colliders==2;
                    string shape=n+":"+(benchmark?1:0)+":"+boxes+":"+lod+":"+(birds?1:0);
                    Clear();
                    if(n.Length<=5 && n[0]!='0') pending=shape;
                    vyunok=match;
                    return true;
                }
            }
            if(line=="BoxCollider does not support negative scale or size.") boxes=Math.Min(999,boxes+1);
            if(line.StartsWith("Renderer ",StringComparison.Ordinal) && line.Contains("LODGroup")) lod=Math.Min(999,lod+1);
            if(line.StartsWith("BirdDomainManager Awake",StringComparison.Ordinal)) birds=true;
            if(line.StartsWith("A scripted object (probably RF4.Client.Test.Benchmark?) has a different serialization layout",StringComparison.Ordinal)) {
                benchmark=true;
                linesLeft=16;
                colliders=0;
            } else if(linesLeft>0) {
                if(line=="BoxCollider does not support negative scale or size.") colliders++;
                linesLeft--;
            }
            return false;
        }
    }
}
