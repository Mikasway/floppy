// slot's LCD 1x (lcd1x, jdgleaver, after Gigaherz's lcd3x): a grid between the PSP's
// 480x272 pixels and scanlines on its lines, whatever size PPSSPP renders at.
#ifdef GL_ES
precision mediump float;
precision mediump int;
#endif
uniform sampler2D sampler0;
varying vec2 v_position;
void main() {
	vec2 angle = 6.2831853 * (v_position * vec2(480.0, 272.0) - 0.25);
	vec3 c = texture2D(sampler0, v_position).rgb;
	c *= ((16.0 + sin(angle.y)) / 17.0) * ((4.0 + sin(angle.x)) / 5.0);
	gl_FragColor = vec4(c, 1.0);
}
