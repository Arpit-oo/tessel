import { mount } from 'svelte';
import './styles/theme.css';
import App from './App.svelte';
import DesktopEditor from './screens/DesktopEditor.svelte';
import { isPcEditor } from './lib/host';

// `/settings` on the host's loopback listener is the PC settings window (tray → Settings…).
const Root = isPcEditor() ? DesktopEditor : App;

export default mount(Root, { target: document.getElementById('app')! });
