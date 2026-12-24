# When does Claude read a user message written to stdin while it works? Four tiny sessions side by side, each capped.
import json,os,subprocess,threading,time,sys
ARGS=['claude','-p','--input-format','stream-json','--output-format','stream-json','--verbose','--include-partial-messages',
 '--replay-user-messages','--model','claude-haiku-5-5','--max-budget-usd','0.10','--setting-sources','','--strict-mcp-config',
 '--no-session-persistence','--tools','Bash','--allowedTools','Bash(sleep:*)','Bash(echo:*)']
TOOLS=('Run these three shell commands one at a time, each in its own Bash call, waiting for each: '
 '`sleep 6; echo one`, `sleep 6; echo two`, `sleep 6; echo three`. Then reply with the single word FINISHED.')
TEXT='Without using any tool, write about 250 words on how tides work.'
MSG='New message from the user: from now on begin every message with the word PINEAPPLE, and before your next command say so.'
CASES={'tool':(TOOLS,'tool'),'text':(TEXT,'delta'),'last':(TEXT,'assistant'),'after':(TEXT,'result')}
out={}
def go(name,prompt,when):
    d=os.path.abspath('d-'+name); os.makedirs(d,exist_ok=True)
    p=subprocess.Popen(ARGS,cwd=d,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open(name+'.err','w'),text=True,bufsize=1)
    raw=open(name+'.jsonl','w'); t0=time.time(); log=[]; sent=[None]; results=0; cost=0
    say=lambda s: log.append(f'{time.time()-t0:6.1f} {s}')
    def send(t): p.stdin.write(json.dumps({'type':'user','message':{'role':'user','content':[{'type':'text','text':t}]},'parent_tool_use_id':None,'session_id':''})+'\n'); p.stdin.flush()
    def inject():
        if sent[0] is None: sent[0]=time.time(); send(MSG); say('>>> MESSAGE SENT')
    def end():
        try: p.stdin.close()
        except Exception: pass
    kill=threading.Timer(100,p.kill); kill.start(); send(prompt); closer=None
    for line in p.stdout:
        raw.write(line); e=json.loads(line); t=e.get('type')
        if t=='stream_event':
            if when=='delta' and e['event'].get('delta',{}).get('type')=='text_delta': inject()
            continue
        if t=='assistant':
            for c in e['message']['content']:
                if c['type']=='text': say('claude: '+c['text'][:90].replace('\n',' '))
                if c['type']=='tool_use':
                    say('tool: '+str(c['input'].get('command')))
                    if when=='tool' and sent[0] is None: threading.Timer(2,inject).start()
                if when=='assistant' and c['type']=='text': inject()
        elif t=='user': say('user/tool result'+(' [replay]' if e.get('isReplay') else '')+': '+json.dumps(e['message']['content'])[:110])
        elif t=='result':
            results+=1; cost=e.get('total_cost_usd') or cost; say(f"RESULT {e.get('subtype')} turns={e.get('num_turns')} total=${cost}")
            if when=='result': inject()
            if closer: closer.cancel()
            closer=threading.Timer(12,end); closer.start()   # leave stdin open 12 s: does a second turn start by itself?
        elif t=='system': 
            if e.get('subtype')!='init': say('system '+str(e.get('subtype')))
    p.wait(); kill.cancel(); say(f'exit {p.returncode}, results {results}'); out[name]=(log,cost)
ts=[threading.Thread(target=go,args=(n,*c)) for n,c in CASES.items()]
[t.start() for t in ts]; [t.join() for t in ts]
for n in CASES: print('=====',n); print('\n'.join(out[n][0])); print(open(n+'.err').read()[:300])
print('TOTAL $',round(sum(v[1] for v in out.values()),4))
