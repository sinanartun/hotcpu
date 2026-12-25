import json, importlib.util, sys
import rn115, er115
T={}
for m in ["tx1","tx2","tx3","tx4"]:
    spec=importlib.util.spec_from_file_location(m, m+".py"); mod=importlib.util.module_from_spec(spec); spec.loader.exec_module(mod); T.update(mod.T)
out={}
for k,v in T.items():
    assert len(v["b"])==8 and len(v["f"])==10 and len(rn115.RN[k])==5, k
    parts=[v["p1"], v["p2"], v["head"]+"\n"+"\n".join("- "+x for x in v["b"])]
    if v.get("note"): parts.append(v["note"])
    parts.append(v["p3"]+" "+er115.ER[k])  # error-report sentence from 1.15
    desc="\n\n".join(parts)
    rn=list(rn115.RN[k])  # 1.15 "What's new"; rn114.py and rn113.py keep older lists, tx1-tx4 the 1.0.12 list
    if v.get("rnote"): rn.append(v["rnote"])
    rel="\n".join("- "+x for x in rn)
    out[k]={"title":"hotcpu","description":desc,"releaseNotes":rel,"features":v["f"]}
    bad=[x for x in v["f"] if len(x)>200]
    print(f"{k:8} desc={len(desc):5} rn={len(rel):5} maxfeat={max(len(x) for x in v['f'])}", "BAD" if len(rel)>1500 or len(desc)>10000 or bad else "")
print(len(out))
json.dump(out, open("store-listings.json","w",encoding="utf-8"), ensure_ascii=False, indent=1)
