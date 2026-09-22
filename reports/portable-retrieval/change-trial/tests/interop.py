"""Cross-engine continuation against independently retained host selections."""
import argparse
import json
from pathlib import Path
import sys
from contract_suite import Engine,canonical,seal,wire

def run(commands):
    engines=[Engine(cmd) for cmd in commands];report=[]
    try:
        files=sorted((Path(__file__).resolve().parents[1]/'fixtures').glob('*.json'))
        assert [f.name for f in files]==['documents.json','equipment.json','subscriptions.json'], 'missing or extra fixture'
        for f in files:
            s=json.loads(f.read_text());packets=[e.call(op='prepare',selection=s,max_bytes=4096) for e in engines]
            assert all('error' not in p for p in packets),packets
            assert all(p==packets[0] for p in packets),'initial packets differ'
            p=packets[0];pages=0;refs=[]
            def drain(resource):
                nonlocal pages
                cur=None;offset=0;result='' if resource.startswith('node:') else []
                for i in range(5000):
                    # Alternate consumers, and compare both producers at every continuation.
                    args=dict(op='read',selection=s,packet=packets[i%len(engines)],resource=resource,cursor=cur,max_bytes=4096 if i%2 else 8192)
                    ps=[e.call(**args) for e in engines];assert all('error' not in x for x in ps),ps
                    assert all(x==ps[0] for x in ps),'pages differ';a=ps[i%len(engines)]
                    assert a==seal(a) and len(wire(a))<=args['max_bytes']
                    assert a['offset']==offset;part=a['text' if isinstance(result,str) else 'items'];result+=part;offset+=len(part);pages+=1
                    if a['next_cursor'] is None:assert offset==a['total'];return result
                    assert part;cur=a['next_cursor']
                raise AssertionError('did not terminate')
            idx=drain('index');assert len(idx)==len(s['nodes']) and len({d['ref'] for d in idx})==len(idx)
            assert {d['ref'] for d in idx}=={n['id'] for n in s['nodes']}
            for r in ('scope','edges','frontier'):assert drain(r)==s[r]
            for n in s['nodes']:assert drain('node:'+n['id'])==canonical(n,False)
            checks=[e.call(op='check',selection=s,packet=p) for e in engines];assert checks[0]==checks[1]
            assert checks[0]['reasons']==([] if s['complete'] else ['incomplete_context'])
            report.append(dict(fixture=f.name,nodes=len(s['nodes']),pages=pages,packet_bytes=len(wire(p)),complete=s['complete'],cross_engine_equal=True,all_node_text_exact=True,check=checks[0]))
        return report
    finally:
        for e in engines:e.close()
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--go',required=True);p.add_argument('--rust',required=True);p.add_argument('--output',required=True);a=p.parse_args()
    results=run([[a.go],[a.rust]]);Path(a.output).write_text(json.dumps(results,indent=2)+'\n');print(json.dumps(results,indent=2))
