// slot's LCD PSP: LCD 1x's grid on the PSP's 480x272 pixels, with the PSP screen's colours
// (hunterk and Pokefan531's psp_color).
#ifdef GL_ES
precision mediump float;
precision mediump int;
#endif
uniform sampler2D sampler0;
varying vec2 v_position;
void main() {
	vec2 angle = 6.2831853 * (v_position * vec2(480.0, 272.0) - 0.25);
	vec3 c = pow(texture2D(sampler0, v_position).rgb, vec3(2.21));
	c = mat3(0.98, 0.04, 0.01,
	         0.20, 0.795, 0.01,
	         -0.18, 0.165, 0.98) * c;
	c = pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
	c *= ((16.0 + sin(angle.y)) / 17.0) * ((4.0 + sin(angle.x)) / 5.0);
	gl_FragColor = vec4(c, 1.0);
}
