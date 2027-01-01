import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "./App.vue";
import "./styles/tailwind.css";
import "./styles/index.less";

const app = createApp(App);
app.use(createPinia());
app.mount("#app");
