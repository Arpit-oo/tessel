# Generates Tessel profiles for the Tab A8 (6x4 landscape; portrait = transposed).
import json, os, sys
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
A = os.path.expandvars
LA = os.environ['LOCALAPPDATA'].replace('\\','/'); RA = os.environ['APPDATA'].replace('\\','/')
def q(v): return json.dumps(v)
def act(a):
    if isinstance(a, str): return q(a)
    return '{ ' + ', '.join(f'{k} = {val(v)}' for k, v in a.items()) + ' }'
def val(v):
    if isinstance(v, dict): return act(v)
    if isinstance(v, list): return '[' + ', '.join(val(x) for x in v) + ']'
    return q(v)
def tile(id, pos, span=(1,1), label=None, icon=None, tap=None, hold=None, long=None, widget=None, style=None):
    s = ['[[tile]]', f'id = {q(id)}', f'pos = [{pos[0]}, {pos[1]}]']
    if tuple(span) != (1,1): s.append(f'span = [{span[0]}, {span[1]}]')
    if label: s.append(f'label = {q(label)}')
    if icon: s.append(f'icon = {q(icon)}')
    if widget: s.append(f'widget = {val(widget)}')
    if style: s.append(f'style = {val(style)}')
    for k, a in (('tap',tap),('long',long),('hold',hold)):
        if a is not None: s.append(f'on.{k} = {act(a)}')
    return '\n'.join(s)
def page(key, name, tiles):
    body = f'name = {q(name)}\ngrid = {{ cols = 6, rows = 4 }}\n\n' + '\n\n'.join(tiles) + '\n'
    open(os.path.join(out, key + '.toml'), 'w', encoding='utf-8', newline='\n').write(body)
VIS = dict(ring='radial', wave='mirror', terrain='bars', led='bars', orb='radial', particles='radial')
if len(sys.argv) > 2 and sys.argv[2] == 'final': VIS = {k: k for k in VIS}
hk = lambda k: {'hotkey': k}
launch = lambda p, *a: {'launch': {'path': p, 'args': list(a)}} if a else {'launch': {'path': p}}
prof = lambda p: {'profile': p}
# VS Code shortcuts: bring VS Code to the front first (open it if it's closed), then the keys.
CODE = lambda: {'focus': {'app': 'Code.exe', 'path': f'{LA}/Programs/Microsoft VS Code/Code.exe'}}
vk = lambda *keys: {'multi': [{'action': CODE()}] + [{'action': hk(k), **({'delay_ms': 60} if i == 0 and len(keys) > 1 else {})} for i, k in enumerate(keys)]}
RED = {'bg': '#3a1212'}
HOME = lambda pos: tile('home', pos, label='Home', icon='house', tap=prof('home'))

page('home', 'Home', [
    tile('clock', (0,0), (2,2), widget={'kind':'clock','style':'dot_matrix','date':True}),
    tile('np', (2,0), (2,2), widget='now_playing'),
    tile('vis', (4,0), (2,1), widget={'kind':'visualizer','style':VIS['ring']}, tap=prof('media')),
    tile('vol', (4,1), widget='volume'),
    tile('cpu', (5,1), widget={'kind':'gauge','metric':'cpu'}, tap=prof('system')),
    tile('p-code', (0,2), label='Code', icon='code', tap=prof('coding')),
    tile('p-studio', (1,2), label='Studio', icon='headphones', tap=prof('media')),
    tile('p-system', (2,2), label='System', icon='activity', tap=prof('system')),
    tile('p-focus', (3,2), label='Focus', icon='brain', tap=prof('focus')),
    tile('p-apps', (4,2), label='Launch', icon='rocket', tap=prof('apps')),
    tile('agents', (5,2), label='Agents', icon='bot', tap={'open_screen':'agents'}),
    tile('lyrics', (0,3), label='Lyrics', icon='mic-vocal', tap={'open_screen':'lyrics'}),
    tile('spotify', (1,3), label='Spotify', icon='disc-3', tap=launch(f'{RA}/Spotify/Spotify.exe')),
    tile('vscode', (2,3), label='VS Code', icon='square-code', tap=launch(f'{LA}/Programs/Microsoft VS Code/Code.exe')),
    tile('zen', (3,3), label='Zen', icon='globe', tap=launch('C:/Program Files/Zen Browser/zen.exe')),
    tile('lock', (4,3), label='Lock', icon='lock', tap={'power':'lock'}),
    tile('sleep', (5,3), label='Sleep', icon='moon', hold={'power':'sleep'}),
])

page('coding', 'Code', [
    tile('agents', (0,0), (2,2), label='Claude agents', icon='bot', tap={'open_screen':'agents'}),
    tile('palette', (2,0), label='Commands', icon='command', tap=vk('ctrl+shift+p')),
    tile('quickopen', (3,0), label='Go to file', icon='file-search', tap=vk('ctrl+p')),
    tile('term', (4,0), label='Terminal', icon='square-terminal', tap=vk('ctrl+`')),
    tile('cpu', (5,0), widget={'kind':'gauge','metric':'cpu'}),
    tile('run', (2,1), label='Run', icon='play', tap=vk('f5'), long=vk('shift+f5')),
    tile('build', (3,1), label='Build', icon='hammer', tap=vk('ctrl+shift+b')),
    tile('find', (4,1), label='Search', icon='search', tap=vk('ctrl+shift+f')),
    tile('ram', (5,1), widget={'kind':'gauge','metric':'ram'}),
    tile('vis', (0,2), (2,1), widget={'kind':'visualizer','style':VIS['wave']}),
    tile('git', (2,2), label='Git', icon='git-branch', tap=vk('ctrl+shift+g')),
    tile('format', (3,2), label='Format', icon='wand-sparkles', tap=vk('shift+alt+f')),
    tile('split', (4,2), label='Split', icon='columns-2', tap=vk('ctrl+\\')),
    tile('gpu', (5,2), widget={'kind':'gauge','metric':'gpu'}),
    tile('claude', (0,3), label='New Claude', icon='sparkles', tap=launch(f'{LA}/Microsoft/WindowsApps/wt.exe', 'new-tab', 'claude')),
    tile('sidebar', (1,3), label='Sidebar', icon='panel-left', tap=vk('ctrl+b')),
    tile('saveall', (2,3), label='Save all', icon='save', tap=vk('ctrl+k', 's')),
    tile('zen', (3,3), label='Zen mode', icon='maximize', tap=vk('ctrl+k', 'z')),
    tile('pomo', (4,3), widget={'kind':'timer','minutes':25}),
    HOME((5,3)),
])

page('media', 'Studio', [
    tile('np', (0,0), (3,2), widget='now_playing'),
    tile('vis', (3,0), (3,2), widget={'kind':'visualizer','style':VIS['terrain']}),
    tile('lyr', (0,2), (3,2), widget={'kind':'lyrics'}, tap={'open_screen':'lyrics'}),
    tile('prev', (3,2), label='Previous', icon='skip-back', tap={'media':'prev'}),
    tile('play', (4,2), label='Play / Pause', icon='play', tap={'media':'play_pause'}),
    tile('next', (5,2), label='Next', icon='skip-forward', tap={'media':'next'}),
    tile('vol', (3,3), widget='volume'),
    tile('spotify', (4,3), label='Spotify', icon='disc-3', tap=launch(f'{RA}/Spotify/Spotify.exe')),
    HOME((5,3)),
])

page('system', 'System', [
    tile('cpu', (0,0), widget={'kind':'gauge','metric':'cpu'}),
    tile('ram', (1,0), widget={'kind':'gauge','metric':'ram'}),
    tile('gpu', (2,0), widget={'kind':'gauge','metric':'gpu'}),
    tile('gput', (3,0), widget={'kind':'gauge','metric':'gpu_temp'}),
    tile('net', (4,0), widget={'kind':'gauge','metric':'net'}),
    tile('taskmgr', (5,0), label='Task Manager', icon='list-checks', tap=hk('ctrl+shift+escape')),
    tile('vis', (0,1), (2,1), widget={'kind':'visualizer','style':VIS['led']}),
    tile('shot', (2,1), label='Screenshot', icon='scissors', tap=hk('win+shift+s')),
    tile('clip', (3,1), label='Clipboard', icon='clipboard-list', tap=hk('win+v')),
    tile('emoji', (4,1), label='Emoji', icon='face-grinning', tap=hk('win+.')),
    tile('files', (5,1), label='Files', icon='folder', tap=hk('win+e')),
    tile('tasks', (0,2), label='Task view', icon='layout-grid', tap=hk('win+tab')),
    tile('deskl', (1,2), label='Desktop ←', icon='arrow-left', tap=hk('ctrl+win+left')),
    tile('deskr', (2,2), label='Desktop →', icon='arrow-right', tap=hk('ctrl+win+right')),
    tile('showdesk', (3,2), label='Show desktop', icon='monitor', tap=hk('win+d')),
    tile('settings', (4,2), label='Settings', icon='settings', tap=hk('win+i')),
    tile('notif', (5,2), label='Notifications', icon='bell', tap=hk('win+n')),
    tile('lock', (0,3), label='Lock', icon='lock', tap={'power':'lock'}),
    tile('sleep', (1,3), label='Sleep', icon='moon', hold={'power':'sleep'}),
    tile('restart', (2,3), label='Restart', icon='rotate-ccw', hold={'power':'restart'}, style=RED),
    tile('shutdown', (3,3), label='Shutdown', icon='power', hold={'power':'shutdown'}, style=RED),
    tile('mute', (4,3), label='Mute', icon='volume-x', tap={'media':'mute'}),
    HOME((5,3)),
])

page('focus', 'Focus', [
    tile('clock', (0,0), (3,2), widget={'kind':'clock','style':'dot_matrix','seconds':True,'date':True}),
    tile('pomo', (3,0), (2,2), widget={'kind':'timer','minutes':25}),
    tile('break', (5,0), widget={'kind':'timer','minutes':5}),
    tile('watch', (5,1), widget={'kind':'timer','mode':'stopwatch'}),
    tile('vis', (0,2), (2,2), widget={'kind':'visualizer','style':VIS['orb']}),
    tile('lyr', (2,2), (2,2), widget={'kind':'lyrics'}),
    tile('notion', (4,2), label='Notion', icon='notebook-pen', tap=launch(f'{LA}/Programs/Notion/Notion.exe')),
    tile('obsidian', (5,2), label='Obsidian', icon='gem', tap=launch('C:/Program Files/Obsidian/Obsidian.exe')),
    tile('dnd', (4,3), label='Notifications', icon='bell-off', tap=hk('win+n')),
    HOME((5,3)),
])

page('apps', 'Launch', [
    tile('vscode', (0,0), label='VS Code', icon='square-code', tap=launch(f'{LA}/Programs/Microsoft VS Code/Code.exe')),
    tile('chrome', (1,0), label='Chrome', icon='earth', tap=launch('C:/Program Files/Google/Chrome/Application/chrome.exe')),
    tile('brave', (2,0), label='Brave', icon='shield', tap=launch('C:/Program Files/BraveSoftware/Brave-Browser/Application/brave.exe')),
    tile('zen', (3,0), label='Zen', icon='globe', tap=launch('C:/Program Files/Zen Browser/zen.exe')),
    tile('spotify', (4,0), label='Spotify', icon='disc-3', tap=launch(f'{RA}/Spotify/Spotify.exe')),
    tile('discord', (5,0), label='Discord', icon='message-circle', tap=launch(f'{LA}/Discord/Update.exe', '--processStart', 'Discord.exe')),
    tile('telegram', (0,1), label='Telegram', icon='send', tap=launch(f'{RA}/Telegram Desktop/Telegram.exe')),
    tile('signal', (1,1), label='Signal', icon='message-square-lock', tap=launch(f'{LA}/Programs/signal-desktop/Signal.exe')),
    tile('notion', (2,1), label='Notion', icon='notebook-pen', tap=launch(f'{LA}/Programs/Notion/Notion.exe')),
    tile('obsidian', (3,1), label='Obsidian', icon='gem', tap=launch('C:/Program Files/Obsidian/Obsidian.exe')),
    tile('terminal', (4,1), label='Terminal', icon='square-terminal', tap=launch(f'{LA}/Microsoft/WindowsApps/wt.exe')),
    tile('files', (5,1), label='Files', icon='folder', tap=hk('win+e')),
    tile('steam', (0,2), label='Steam', icon='gamepad-2', tap={'url':'steam://open/main'}),
    tile('vlc', (1,2), label='VLC', icon='clapperboard', tap=launch('C:/Program Files/VideoLAN/VLC/vlc.exe')),
    tile('flameshot', (2,2), label='Flameshot', icon='flame', tap=launch('C:/Program Files/Flameshot/bin/flameshot.exe', 'gui')),
    tile('ollama', (3,2), label='Ollama', icon='brain-circuit', tap=launch(f'{LA}/Programs/Ollama/ollama app.exe')),
    tile('claude', (4,2), label='Claude', icon='sparkles', tap={'url':'https://claude.ai'}),
    tile('github', (5,2), label='GitHub', icon='git-fork', tap={'url':'https://github.com'}),
    tile('youtube', (0,3), label='YouTube', icon='tv-minimal-play', tap={'url':'https://youtube.com'}),
    tile('gmail', (1,3), label='Gmail', icon='mail', tap={'url':'https://mail.google.com'}),
    tile('dmute', (2,3), label='Discord mute', icon='mic-off', tap=hk('ctrl+shift+m')),
    tile('ddeaf', (3,3), label='Deafen', icon='headphone-off', tap=hk('ctrl+shift+d')),
    tile('agents', (4,3), label='Agents', icon='bot', tap={'open_screen':'agents'}),
    HOME((5,3)),
])
